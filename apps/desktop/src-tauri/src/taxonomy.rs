//! Biological knowledge: taxonomy resolution and sourced facts from WoRMS and OBIS.
//!
//! Rules: every fact keeps its provider, record id, URL, license and retrieval time; nothing is
//! generated; unknown stays unknown; results are cached in SQLite so the desktop works offline.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::db::taxa::{self as repo, BiologicalFact, CommonName, Taxon};
use crate::db::{Db, now};
use crate::error::{AppError, AppResult};

const WORMS: &str = "https://www.marinespecies.org/rest";
const OBIS: &str = "https://api.obis.org/v3";
const WORMS_LICENSE: &str = "CC BY 4.0 (World Register of Marine Species)";
const OBIS_LICENSE: &str = "CC0/CC BY per dataset (Ocean Biodiversity Information System)";
/// Facts older than this are refreshed when online.
const FACTS_TTL_DAYS: i64 = 30;
const NEGATIVE_TTL_DAYS: i64 = 7;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaxonProfile {
    pub taxon: Taxon,
    pub facts: Vec<BiologicalFact>,
    /// Fields we display, each `Some(fact)` or `None` = UNKNOWN. Keeps the UI honest.
    pub fields: Vec<FieldStatus>,
    pub offline: bool,
    pub attribution: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FieldStatus {
    pub field: String,
    pub known: bool,
}

pub const FACT_FIELDS: &[&str] = &[
    "description",
    "distribution",
    "habitat",
    "depth_range",
    "lifespan",
    "diet",
    "behavior",
    "ecological_importance",
    "conservation_status",
    "interesting_fact",
];

fn client() -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent("ReefChronicle/0.1 (local-first reef monitoring; contact via repository)")
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| AppError::internal(format!("http client: {e}")))
}

/// Strips "sp."/rank suffixes so "Acropora sp." or "Teleostei (class)" resolve to the taxon.
pub fn normalize_query(name: &str) -> String {
    let mut s = name.trim().to_string();
    if let Some(i) = s.find(" (") {
        s.truncate(i);
    }
    for suffix in [" sp.", " spp.", " sp", " cf.", " aff."] {
        if let Some(stripped) = s.strip_suffix(suffix) {
            s = stripped.to_string();
        }
    }
    s.trim().to_string()
}

fn days_since(iso: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(iso)
        .map(|t| (chrono::Utc::now() - t.with_timezone(&chrono::Utc)).num_days())
        .unwrap_or(i64::MAX)
}

/// Resolves a name (or AphiaID) to a taxon, from cache first, then WoRMS.
pub async fn resolve(
    db: &Db,
    name: &str,
    aphia_id: Option<i64>,
    allow_network: bool,
) -> AppResult<Option<Taxon>> {
    if let Some(a) = aphia_id
        && let Some(t) = repo::by_aphia(db, a)?
    {
        return Ok(Some(t));
    }
    let query = normalize_query(name);
    if query.is_empty() {
        return Ok(None);
    }
    if let Some(l) = repo::lookup(db, &query)? {
        match (l.status.as_str(), &l.taxon_id) {
            ("FOUND", Some(id)) => return Ok(Some(repo::get(db, id)?)),
            ("NOT_FOUND", _) if days_since(&l.looked_up_at) < NEGATIVE_TTL_DAYS => return Ok(None),
            _ => {}
        }
    }
    if let Some(t) = repo::by_name(db, &query)? {
        return Ok(Some(t));
    }
    if !allow_network {
        return Ok(None);
    }
    match worms_lookup(aphia_id, &query).await {
        Ok(Some(mut t)) => {
            if let Some(a) = t.aphia_id
                && let Ok(names) = worms_vernaculars(a).await
            {
                t.common_names = names;
            }
            let saved = repo::upsert(db, &t)?;
            repo::remember_lookup(db, &query, Some(&saved.id), "WoRMS", "FOUND", None)?;
            Ok(Some(saved))
        }
        Ok(None) => {
            repo::remember_lookup(db, &query, None, "WoRMS", "NOT_FOUND", None)?;
            Ok(None)
        }
        Err(e) => {
            repo::remember_lookup(db, &query, None, "WoRMS", "ERROR", Some(&e.to_string()))?;
            Err(e)
        }
    }
}

/// Full profile: taxon + facts (refreshed from providers when stale and online).
pub async fn profile(db: &Db, taxon_id: &str, allow_network: bool) -> AppResult<TaxonProfile> {
    let taxon = repo::get(db, taxon_id)?;
    let stale = taxon
        .facts_retrieved_at
        .as_deref()
        .map(|t| days_since(t) >= FACTS_TTL_DAYS)
        .unwrap_or(true);
    let mut offline = false;
    if stale && allow_network {
        match fetch_facts(&taxon).await {
            Ok((worms, obis)) => {
                repo::replace_facts(db, taxon_id, "WoRMS", &worms)?;
                repo::replace_facts(db, taxon_id, "OBIS", &obis)?;
                repo::mark_facts_retrieved(db, taxon_id)?;
            }
            Err(e) => {
                log::warn!("facts for {}: {e}", taxon.scientific_name);
                offline = true;
            }
        }
    } else if stale {
        offline = true;
    }
    let taxon = repo::get(db, taxon_id)?;
    let facts = repo::facts(db, taxon_id)?;
    let fields = FACT_FIELDS
        .iter()
        .map(|f| FieldStatus {
            field: f.to_string(),
            known: facts.iter().any(|x| x.field == *f),
        })
        .collect();
    let mut attribution = vec![format!(
        "Taxonomy: WoRMS Editorial Board. World Register of Marine Species. {}",
        taxon
            .source_url
            .clone()
            .unwrap_or_else(|| "https://www.marinespecies.org".into())
    )];
    if facts.iter().any(|f| f.source_provider == "OBIS") {
        attribution.push(
            "Occurrence data: OBIS (https://obis.org), datasets under their own licenses".into(),
        );
    }
    Ok(TaxonProfile {
        taxon,
        facts,
        fields,
        offline,
        attribution,
    })
}

// ── WoRMS ────────────────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
#[allow(non_snake_case)]
struct AphiaRecord {
    AphiaID: i64,
    url: Option<String>,
    scientificname: String,
    authority: Option<String>,
    status: Option<String>,
    rank: Option<String>,
    valid_AphiaID: Option<i64>,
    valid_name: Option<String>,
    kingdom: Option<String>,
    phylum: Option<String>,
    class: Option<String>,
    order: Option<String>,
    family: Option<String>,
    genus: Option<String>,
    citation: Option<String>,
}

impl AphiaRecord {
    fn into_taxon(self) -> Taxon {
        let is_species = self.rank.as_deref() == Some("Species");
        Taxon {
            id: String::new(),
            aphia_id: Some(self.AphiaID),
            species: if is_species {
                Some(self.scientificname.clone())
            } else {
                None
            },
            scientific_name: self.scientificname,
            rank: self.rank,
            kingdom: self.kingdom,
            phylum: self.phylum,
            class: self.class,
            order: self.order,
            family: self.family,
            genus: self.genus,
            authority: self.authority,
            status: self.status,
            common_names: vec![],
            source_provider: Some("WoRMS".into()),
            source_record_id: Some(self.AphiaID.to_string()),
            source_url: self.url,
            citation: self.citation,
            valid_aphia_id: self.valid_AphiaID,
            valid_name: self.valid_name,
            retrieved_at: Some(now()),
            facts_retrieved_at: None,
        }
    }
}

async fn worms_lookup(aphia_id: Option<i64>, name: &str) -> AppResult<Option<Taxon>> {
    let c = client()?;
    if let Some(a) = aphia_id {
        let resp = c
            .get(format!("{WORMS}/AphiaRecordByAphiaID/{a}"))
            .send()
            .await
            .map_err(net)?;
        if resp.status().as_u16() == 204 || resp.status().as_u16() == 404 {
            return Ok(None);
        }
        let rec: AphiaRecord = resp
            .error_for_status()
            .map_err(net)?
            .json()
            .await
            .map_err(net)?;
        return Ok(Some(rec.into_taxon()));
    }
    let url = format!(
        "{WORMS}/AphiaRecordsByName/{}?like=false&marine_only=true",
        urlencode(name)
    );
    let resp = c.get(&url).send().await.map_err(net)?;
    if resp.status().as_u16() == 204 || resp.status().as_u16() == 404 {
        return Ok(None);
    }
    let records: Vec<AphiaRecord> = resp
        .error_for_status()
        .map_err(net)?
        .json()
        .await
        .map_err(net)?;
    // Prefer accepted names; fall back to the first record.
    let best = records
        .iter()
        .position(|r| r.status.as_deref() == Some("accepted"))
        .unwrap_or(0);
    Ok(records.into_iter().nth(best).map(AphiaRecord::into_taxon))
}

#[derive(Debug, Deserialize)]
struct Vernacular {
    vernacular: String,
    language_code: Option<String>,
}

async fn worms_vernaculars(aphia_id: i64) -> AppResult<Vec<CommonName>> {
    let c = client()?;
    let resp = c
        .get(format!("{WORMS}/AphiaVernacularsByAphiaID/{aphia_id}"))
        .send()
        .await
        .map_err(net)?;
    if resp.status().as_u16() == 204 {
        return Ok(vec![]);
    }
    let list: Vec<Vernacular> = resp
        .error_for_status()
        .map_err(net)?
        .json()
        .await
        .map_err(net)?;
    let mut names: Vec<CommonName> = list
        .into_iter()
        .map(|v| CommonName {
            name: v.vernacular,
            language: v.language_code,
            source: "WoRMS".into(),
        })
        .collect();
    // English first, then the rest in a stable order.
    names.sort_by_key(|n| (n.language.as_deref() != Some("eng"), n.name.to_lowercase()));
    names.truncate(40);
    Ok(names)
}

#[derive(Debug, Deserialize, Default)]
#[allow(non_snake_case)]
struct Attribute {
    measurementType: Option<String>,
    measurementValue: Option<String>,
    source_id: Option<i64>,
    reference: Option<String>,
    #[serde(default)]
    children: Vec<Attribute>,
}

fn flatten_attributes(
    attrs: &[Attribute],
    parent: Option<&str>,
    out: &mut Vec<(String, String, Option<i64>, Option<String>)>,
) {
    for a in attrs {
        let ty = a.measurementType.clone().unwrap_or_default();
        let val = a.measurementValue.clone().unwrap_or_default();
        let key = match parent {
            Some(p) => format!("{p} / {ty}"),
            None => ty.clone(),
        };
        out.push((key.clone(), val, a.source_id, a.reference.clone()));
        flatten_attributes(&a.children, Some(&key), out);
    }
}

#[derive(Debug, Deserialize)]
#[allow(non_snake_case)]
struct Distribution {
    locality: Option<String>,
    higherGeography: Option<String>,
    establishmentMeans: Option<String>,
}

/// Facts from WoRMS attributes + distributions and OBIS occurrence statistics.
async fn fetch_facts(taxon: &Taxon) -> AppResult<(Vec<BiologicalFact>, Vec<BiologicalFact>)> {
    let Some(aphia) = taxon.aphia_id else {
        return Ok((vec![], vec![]));
    };
    let c = client()?;
    let ts = now();
    let record_url = taxon.source_url.clone().unwrap_or_else(|| {
        format!("https://www.marinespecies.org/aphia.php?p=taxdetails&id={aphia}")
    });
    let mk = |field: &str,
              text: String,
              json_v: Option<Value>,
              provider: &str,
              record: Option<String>,
              url: String,
              license: &str| BiologicalFact {
        id: String::new(),
        taxon_id: taxon.id.clone(),
        field: field.into(),
        value_text: Some(text),
        value_json: json_v,
        source_provider: provider.into(),
        source_record_id: record,
        source_url: Some(url),
        license: Some(license.into()),
        retrieved_at: ts.clone(),
    };

    let mut worms: Vec<BiologicalFact> = Vec::new();
    let attr_resp = c
        .get(format!("{WORMS}/AphiaAttributesByAphiaID/{aphia}"))
        .send()
        .await
        .map_err(net)?;
    if attr_resp.status().is_success() && attr_resp.status().as_u16() != 204 {
        let attrs: Vec<Attribute> = attr_resp.json().await.unwrap_or_default();
        let mut flat = Vec::new();
        flatten_attributes(&attrs, None, &mut flat);
        let mut other: Vec<Value> = Vec::new();
        for (key, val, source_id, reference) in flat {
            let lower = key.to_lowercase();
            let rec = source_id.map(|s| s.to_string());
            let url = record_url.clone();
            if lower.ends_with("iucn red list category") {
                worms.push(mk(
                    "conservation_status",
                    format!("IUCN Red List: {val}"),
                    reference.clone().map(|r| json!({"reference": r})),
                    "WoRMS",
                    rec,
                    url,
                    WORMS_LICENSE,
                ));
            } else if lower.ends_with("cites annex") {
                worms.push(mk(
                    "conservation_status",
                    format!("CITES Appendix {val}"),
                    reference.clone().map(|r| json!({"reference": r})),
                    "WoRMS",
                    rec,
                    url,
                    WORMS_LICENSE,
                ));
            } else if lower.contains("feeding type") || lower.contains("diet") {
                worms.push(mk(
                    "diet",
                    val.clone(),
                    None,
                    "WoRMS",
                    rec,
                    url,
                    WORMS_LICENSE,
                ));
            } else if lower.contains("functional group") || lower.contains("body size") {
                worms.push(mk(
                    "description",
                    format!("{key}: {val}"),
                    None,
                    "WoRMS",
                    rec,
                    url,
                    WORMS_LICENSE,
                ));
            } else if lower.contains("environment")
                || lower.contains("habitat")
                || lower.contains("depth")
            {
                worms.push(mk(
                    "habitat",
                    format!("{key}: {val}"),
                    None,
                    "WoRMS",
                    rec,
                    url,
                    WORMS_LICENSE,
                ));
            } else if lower.contains("soniferous")
                || lower.contains("behaviour")
                || lower.contains("behavior")
            {
                worms.push(mk(
                    "behavior",
                    format!("{key}: {val}"),
                    None,
                    "WoRMS",
                    rec,
                    url,
                    WORMS_LICENSE,
                ));
            } else if !val.is_empty()
                && !lower.contains("identifier")
                && !lower.contains("year assessed")
                && !lower.contains("criteria")
            {
                other.push(json!({"attribute": key, "value": val}));
            }
        }
        if !other.is_empty() {
            worms.push(mk(
                "interesting_fact",
                other
                    .iter()
                    .take(6)
                    .filter_map(|o| {
                        Some(format!(
                            "{}: {}",
                            o["attribute"].as_str()?,
                            o["value"].as_str()?
                        ))
                    })
                    .collect::<Vec<_>>()
                    .join(" · "),
                Some(Value::Array(other)),
                "WoRMS",
                Some(aphia.to_string()),
                record_url.clone(),
                WORMS_LICENSE,
            ));
        }
    }
    let dist_resp = c
        .get(format!("{WORMS}/AphiaDistributionsByAphiaID/{aphia}"))
        .send()
        .await
        .map_err(net)?;
    if dist_resp.status().is_success() && dist_resp.status().as_u16() != 204 {
        let dists: Vec<Distribution> = dist_resp.json().await.unwrap_or_default();
        let mut regions: Vec<String> = dists
            .iter()
            .filter_map(|d| d.higherGeography.clone().or_else(|| d.locality.clone()))
            .collect();
        regions.sort();
        regions.dedup();
        if !regions.is_empty() {
            let localities: Vec<Value> = dists.iter().map(|d| json!({"locality": d.locality, "region": d.higherGeography, "establishment": d.establishmentMeans})).collect();
            let shown: Vec<String> = regions.iter().take(8).cloned().collect();
            let more = regions.len().saturating_sub(8);
            worms.push(mk(
                "distribution",
                format!(
                    "Recorded in {}{}",
                    shown.join(", "),
                    if more > 0 {
                        format!(" and {more} more regions")
                    } else {
                        String::new()
                    }
                ),
                Some(Value::Array(localities)),
                "WoRMS",
                Some(aphia.to_string()),
                record_url.clone(),
                WORMS_LICENSE,
            ));
        }
    }

    let mut obis: Vec<BiologicalFact> = Vec::new();
    if let Ok(resp) = c
        .get(format!("{OBIS}/statistics?taxonid={aphia}"))
        .send()
        .await
        && resp.status().is_success()
        && let Ok(stats) = resp.json::<Value>().await
    {
        let records = stats["records"].as_i64().unwrap_or(0);
        if records > 0 {
            let years = stats["yearrange"]
                .as_array()
                .map(|a| a.iter().filter_map(Value::as_i64).collect::<Vec<_>>());
            let span = years
                .as_ref()
                .filter(|y| y.len() == 2)
                .map(|y| format!(" between {} and {}", y[0], y[1]))
                .unwrap_or_default();
            obis.push(mk(
                "ecological_importance",
                format!("{records} occurrence records in OBIS from {} datasets{span}. Record counts reflect survey effort, not abundance.", stats["datasets"].as_i64().unwrap_or(0)),
                Some(stats.clone()),
                "OBIS",
                Some(aphia.to_string()),
                format!("https://obis.org/taxon/{aphia}"),
                OBIS_LICENSE,
            ));
        }
    }
    Ok((worms, obis))
}

fn net(e: reqwest::Error) -> AppError {
    AppError::Internal(format!("taxonomy provider: {e}"))
}

fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_display_names_to_lookup_queries() {
        assert_eq!(normalize_query("Acropora sp."), "Acropora");
        assert_eq!(normalize_query("Teleostei (class)"), "Teleostei");
        assert_eq!(normalize_query("  Chelonia mydas "), "Chelonia mydas");
        assert_eq!(normalize_query("Pocillopora cf."), "Pocillopora");
        assert_eq!(urlencode("Chelonia mydas"), "Chelonia%20mydas");
    }

    #[test]
    fn flattens_nested_attributes() {
        let attrs = vec![Attribute {
            measurementType: Some("Species importance to society".into()),
            measurementValue: Some("IUCN Red List".into()),
            source_id: Some(1),
            reference: None,
            children: vec![Attribute {
                measurementType: Some("IUCN Red List Category".into()),
                measurementValue: Some("Endangered".into()),
                source_id: Some(1),
                reference: Some("IUCN".into()),
                children: vec![],
            }],
        }];
        let mut flat = Vec::new();
        flatten_attributes(&attrs, None, &mut flat);
        assert_eq!(flat.len(), 2);
        assert!(flat[1].0.ends_with("IUCN Red List Category"));
        assert_eq!(flat[1].1, "Endangered");
    }

    /// Live provider call; run with `cargo test -- --ignored` when online.
    #[tokio::test]
    #[ignore = "calls WoRMS and OBIS over the network"]
    async fn resolves_green_turtle_with_sourced_facts() {
        let db = Db::open_in_memory().unwrap();
        let t = resolve(&db, "Chelonia mydas", None, true)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(t.aphia_id, Some(137206));
        assert!(
            t.common_names
                .iter()
                .any(|n| n.name.to_lowercase().contains("green"))
        );
        let p = profile(&db, &t.id, true).await.unwrap();
        assert!(
            p.facts
                .iter()
                .any(|f| f.field == "conservation_status" && f.source_provider == "WoRMS")
        );
        assert!(
            p.facts
                .iter()
                .all(|f| f.source_url.is_some() && f.license.is_some())
        );
        let unknown = p.fields.iter().find(|f| f.field == "lifespan").unwrap();
        assert!(
            !unknown.known,
            "lifespan is not provided by WoRMS and must stay unknown"
        );
        // Second call is served from cache and makes no lookup.
        let again = resolve(&db, "chelonia mydas", None, false)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(again.id, t.id);
        assert!(
            resolve(&db, "Notarealtaxon xyz", None, true)
                .await
                .unwrap()
                .is_none()
        );
    }
}
