"""Build data/marine_taxa.json from WoRMS.

The curated candidate list below (scientific name, common name, detector category) is
resolved against the World Register of Marine Species REST API so that every record carries
the accepted name, AphiaID and classification from an authoritative source rather than from
memory. Run manually when the list changes:

    uv run python scripts/build_marine_taxa.py

The output is committed. Tests never call WoRMS.
"""

from __future__ import annotations

import json
import sys
import time
import urllib.parse
import urllib.request
from datetime import UTC, datetime
from pathlib import Path

WORMS = "https://www.marinespecies.org/rest"
OUT = (
    Path(__file__).resolve().parents[1]
    / "src"
    / "reefchronicle_worker"
    / "data"
    / "marine_taxa.json"
)

# (scientific name, common name, detector category)
CANDIDATES: list[tuple[str, str, str]] = [
    # Sea turtles
    ("Chelonia mydas", "Green sea turtle", "turtle"),
    ("Eretmochelys imbricata", "Hawksbill sea turtle", "turtle"),
    ("Caretta caretta", "Loggerhead sea turtle", "turtle"),
    ("Lepidochelys olivacea", "Olive ridley sea turtle", "turtle"),
    ("Dermochelys coriacea", "Leatherback sea turtle", "turtle"),
    # Sharks
    ("Carcharhinus melanopterus", "Blacktip reef shark", "shark"),
    ("Carcharhinus amblyrhynchos", "Grey reef shark", "shark"),
    ("Triaenodon obesus", "Whitetip reef shark", "shark"),
    ("Galeocerdo cuvier", "Tiger shark", "shark"),
    ("Sphyrna lewini", "Scalloped hammerhead shark", "shark"),
    ("Rhincodon typus", "Whale shark", "shark"),
    ("Nebrius ferrugineus", "Tawny nurse shark", "shark"),
    ("Chiloscyllium punctatum", "Brownbanded bamboo shark", "shark"),
    ("Stegostoma tigrinum", "Zebra shark", "shark"),
    ("Alopias pelagicus", "Pelagic thresher shark", "shark"),
    ("Carcharhinus albimarginatus", "Silvertip shark", "shark"),
    # Rays
    ("Mobula birostris", "Giant oceanic manta ray", "ray"),
    ("Mobula alfredi", "Reef manta ray", "ray"),
    ("Taeniura lymma", "Bluespotted ribbontail ray", "ray"),
    ("Aetobatus ocellatus", "Spotted eagle ray", "ray"),
    ("Neotrygon kuhlii", "Bluespotted stingray", "ray"),
    ("Pateobatis fai", "Pink whipray", "ray"),
    ("Urogymnus asperrimus", "Porcupine ray", "ray"),
    # Reef fish: surgeonfish, unicornfish, Moorish idol, rabbitfish
    ("Acanthurus lineatus", "Lined surgeonfish", "fish"),
    ("Acanthurus leucosternon", "Powder blue tang", "fish"),
    ("Paracanthurus hepatus", "Palette surgeonfish", "fish"),
    ("Zebrasoma scopas", "Brown tang", "fish"),
    ("Naso lituratus", "Orangespine unicornfish", "fish"),
    ("Naso unicornis", "Bluespine unicornfish", "fish"),
    ("Zanclus cornutus", "Moorish idol", "fish"),
    ("Siganus vulpinus", "Foxface rabbitfish", "fish"),
    # Butterflyfish and angelfish
    ("Chaetodon auriga", "Threadfin butterflyfish", "fish"),
    ("Chaetodon lunula", "Raccoon butterflyfish", "fish"),
    ("Chaetodon vagabundus", "Vagabond butterflyfish", "fish"),
    ("Heniochus acuminatus", "Pennant coralfish", "fish"),
    ("Pomacanthus imperator", "Emperor angelfish", "fish"),
    ("Pomacanthus semicirculatus", "Semicircle angelfish", "fish"),
    ("Pygoplites diacanthus", "Regal angelfish", "fish"),
    ("Centropyge bicolor", "Bicolor angelfish", "fish"),
    # Damselfish and anemonefish
    ("Amphiprion ocellaris", "Ocellaris clownfish", "fish"),
    ("Amphiprion percula", "Orange clownfish", "fish"),
    ("Amphiprion clarkii", "Clark's anemonefish", "fish"),
    ("Amphiprion perideraion", "Pink skunk clownfish", "fish"),
    ("Premnas biaculeatus", "Maroon clownfish", "fish"),
    ("Chromis viridis", "Blue-green chromis", "fish"),
    ("Dascyllus trimaculatus", "Threespot dascyllus", "fish"),
    ("Dascyllus aruanus", "Whitetail dascyllus", "fish"),
    ("Abudefduf vaigiensis", "Indo-Pacific sergeant", "fish"),
    ("Pomacentrus moluccensis", "Lemon damsel", "fish"),
    # Wrasses and parrotfish
    ("Cheilinus undulatus", "Humphead wrasse", "fish"),
    ("Labroides dimidiatus", "Bluestreak cleaner wrasse", "fish"),
    ("Thalassoma lunare", "Moon wrasse", "fish"),
    ("Gomphosus varius", "Bird wrasse", "fish"),
    ("Bolbometopon muricatum", "Bumphead parrotfish", "fish"),
    ("Chlorurus sordidus", "Daisy parrotfish", "fish"),
    ("Scarus niger", "Dusky parrotfish", "fish"),
    ("Cetoscarus ocellatus", "Spotted parrotfish", "fish"),
    # Groupers, snappers, sweetlips, emperors
    ("Epinephelus fuscoguttatus", "Brown-marbled grouper", "fish"),
    ("Epinephelus lanceolatus", "Giant grouper", "fish"),
    ("Cephalopholis miniata", "Coral hind", "fish"),
    ("Cephalopholis argus", "Peacock hind", "fish"),
    ("Plectropomus leopardus", "Leopard coral grouper", "fish"),
    ("Lutjanus kasmira", "Common bluestripe snapper", "fish"),
    ("Lutjanus bohar", "Two-spot red snapper", "fish"),
    ("Lutjanus gibbus", "Humpback red snapper", "fish"),
    ("Macolor niger", "Black and white snapper", "fish"),
    ("Plectorhinchus chaetodonoides", "Harlequin sweetlips", "fish"),
    ("Plectorhinchus vittatus", "Indian Ocean oriental sweetlips", "fish"),
    ("Monotaxis grandoculis", "Humpnose big-eye bream", "fish"),
    ("Lethrinus olivaceus", "Longface emperor", "fish"),
    # Jacks, barracuda, batfish, fusiliers
    ("Caranx ignobilis", "Giant trevally", "fish"),
    ("Caranx melampygus", "Bluefin trevally", "fish"),
    ("Caranx sexfasciatus", "Bigeye trevally", "fish"),
    ("Sphyraena barracuda", "Great barracuda", "fish"),
    ("Sphyraena qenie", "Blackfin barracuda", "fish"),
    ("Platax teira", "Longfin batfish", "fish"),
    ("Platax orbicularis", "Orbicular batfish", "fish"),
    ("Caesio teres", "Yellow and blueback fusilier", "fish"),
    ("Pterocaesio tile", "Dark-banded fusilier", "fish"),
    # Triggerfish, puffers, boxfish, porcupinefish
    ("Balistoides viridescens", "Titan triggerfish", "fish"),
    ("Balistoides conspicillum", "Clown triggerfish", "fish"),
    ("Rhinecanthus aculeatus", "Picasso triggerfish", "fish"),
    ("Odonus niger", "Redtoothed triggerfish", "fish"),
    ("Arothron nigropunctatus", "Blackspotted puffer", "fish"),
    ("Arothron stellatus", "Starry puffer", "fish"),
    ("Arothron mappa", "Map puffer", "fish"),
    ("Ostracion cubicum", "Yellow boxfish", "fish"),
    ("Diodon hystrix", "Spot-fin porcupinefish", "fish"),
    ("Canthigaster valentini", "Valentin's sharpnose puffer", "fish"),
    # Lionfish, scorpionfish, stonefish, frogfish
    ("Pterois volitans", "Red lionfish", "fish"),
    ("Pterois antennata", "Spotfin lionfish", "fish"),
    ("Dendrochirus zebra", "Zebra lionfish", "fish"),
    ("Synanceia verrucosa", "Reef stonefish", "fish"),
    ("Scorpaenopsis oxycephala", "Tassled scorpionfish", "fish"),
    ("Antennarius commerson", "Giant frogfish", "fish"),
    ("Antennarius pictus", "Painted frogfish", "fish"),
    # Morays, seahorses, pipefish, gobies, blennies, cardinalfish
    ("Gymnothorax javanicus", "Giant moray", "fish"),
    ("Gymnothorax favagineus", "Laced moray", "fish"),
    ("Echidna nebulosa", "Snowflake moray", "fish"),
    ("Rhinomuraena quaesita", "Ribbon eel", "fish"),
    ("Hippocampus kuda", "Common seahorse", "fish"),
    ("Hippocampus bargibanti", "Pygmy seahorse", "fish"),
    ("Hippocampus histrix", "Thorny seahorse", "fish"),
    ("Solenostomus paradoxus", "Ornate ghost pipefish", "fish"),
    ("Amblyeleotris steinitzi", "Steinitz' shrimpgoby", "fish"),
    ("Valenciennea strigata", "Blueband goby", "fish"),
    ("Ecsenius bicolor", "Bicolor blenny", "fish"),
    ("Sphaeramia nematoptera", "Pajama cardinalfish", "fish"),
    ("Pterapogon kauderni", "Banggai cardinalfish", "fish"),
    ("Myripristis murdjan", "Pinecone soldierfish", "fish"),
    ("Sargocentron spiniferum", "Sabre squirrelfish", "fish"),
    ("Mola mola", "Ocean sunfish", "fish"),
    ("Aulostomus chinensis", "Chinese trumpetfish", "fish"),
    ("Fistularia commersonii", "Bluespotted cornetfish", "fish"),
    ("Parupeneus barberinus", "Dash-and-dot goatfish", "fish"),
    ("Oxycirrhites typus", "Longnose hawkfish", "fish"),
    ("Pseudanthias squamipinnis", "Sea goldie", "fish"),
    ("Nemateleotris magnifica", "Fire goby", "fish"),
    ("Pseudobiceros bedfordi", "Persian carpet flatworm", "nudibranch"),
    # Cephalopods
    ("Octopus cyanea", "Day octopus", "octopus"),
    ("Amphioctopus marginatus", "Coconut octopus", "octopus"),
    ("Hapalochlaena lunulata", "Greater blue-ringed octopus", "octopus"),
    ("Thaumoctopus mimicus", "Mimic octopus", "octopus"),
    ("Sepia latimanus", "Broadclub cuttlefish", "octopus"),
    ("Metasepia pfefferi", "Flamboyant cuttlefish", "octopus"),
    ("Sepioteuthis lessoniana", "Bigfin reef squid", "octopus"),
    # Jellyfish
    ("Aurelia aurita", "Moon jellyfish", "jellyfish"),
    ("Mastigias papua", "Spotted jellyfish", "jellyfish"),
    ("Chironex fleckeri", "Australian box jellyfish", "jellyfish"),
    ("Cassiopea andromeda", "Upside-down jellyfish", "jellyfish"),
    ("Chrysaora chinensis", "Pacific sea nettle", "jellyfish"),
    # Crustaceans
    ("Panulirus versicolor", "Painted spiny lobster", "crustacean"),
    ("Panulirus ornatus", "Ornate spiny lobster", "crustacean"),
    ("Stenopus hispidus", "Banded coral shrimp", "crustacean"),
    ("Lysmata amboinensis", "Pacific cleaner shrimp", "crustacean"),
    ("Periclimenes imperator", "Emperor shrimp", "crustacean"),
    ("Odontodactylus scyllarus", "Peacock mantis shrimp", "crustacean"),
    ("Dardanus megistos", "White-spotted hermit crab", "crustacean"),
    ("Hoplophrys oatesi", "Candy crab", "crustacean"),
    ("Lissocarcinus orbicularis", "Sea cucumber crab", "crustacean"),
    # Nudibranchs and sea slugs
    ("Chromodoris annae", "Anna's chromodoris", "nudibranch"),
    ("Chromodoris willani", "Willan's chromodoris", "nudibranch"),
    ("Hypselodoris bullockii", "Bullock's hypselodoris", "nudibranch"),
    ("Nembrotha kubaryana", "Variable neon slug", "nudibranch"),
    ("Phyllidia varicosa", "Varicose wart slug", "nudibranch"),
    ("Glossodoris cincta", "Girdled glossodoris", "nudibranch"),
    ("Hexabranchus sanguineus", "Spanish dancer", "nudibranch"),
    ("Pteraeolidia ianthina", "Blue dragon nudibranch", "nudibranch"),
    ("Jorunna funebris", "Dotted nudibranch", "nudibranch"),
    ("Elysia ornata", "Ornate elysia", "nudibranch"),
    # Hard corals (Scleractinia) and fire coral
    ("Acropora millepora", "Staghorn coral (Acropora millepora)", "coral"),
    ("Acropora palmata", "Elkhorn coral", "coral"),
    ("Acropora cervicornis", "Staghorn coral", "coral"),
    ("Acropora hyacinthus", "Table coral (Acropora hyacinthus)", "coral"),
    ("Acropora tenuis", "Acropora tenuis", "coral"),
    ("Acropora digitifera", "Finger staghorn coral", "coral"),
    ("Porites lobata", "Lobe coral", "coral"),
    ("Porites lutea", "Hump coral", "coral"),
    ("Porites cylindrica", "Branching porites", "coral"),
    ("Pocillopora damicornis", "Cauliflower coral", "coral"),
    ("Pocillopora verrucosa", "Rasp coral", "coral"),
    ("Stylophora pistillata", "Hood coral", "coral"),
    ("Seriatopora hystrix", "Bird's nest coral", "coral"),
    ("Montipora capricornis", "Plating montipora", "coral"),
    ("Montipora digitata", "Finger montipora", "coral"),
    ("Montipora foliosa", "Foliose montipora", "coral"),
    ("Favites abdita", "Larger star coral", "coral"),
    ("Favites pentagona", "Favites pentagona", "coral"),
    ("Dipsastraea favus", "Honeycomb coral", "coral"),
    ("Platygyra daedalea", "Lesser valley coral", "coral"),
    ("Diploastrea heliopora", "Diploastrea heliopora", "coral"),
    ("Goniopora columna", "Flowerpot coral", "coral"),
    ("Galaxea fascicularis", "Galaxy coral", "coral"),
    ("Fungia fungites", "Mushroom coral", "coral"),
    ("Lobophyllia hemprichii", "Lobed brain coral", "coral"),
    ("Turbinaria reniformis", "Yellow scroll coral", "coral"),
    ("Turbinaria mesenterina", "Disc coral", "coral"),
    ("Pavona cactus", "Cactus coral", "coral"),
    ("Pachyseris speciosa", "Serpent coral", "coral"),
    ("Echinopora lamellosa", "Hedgehog coral", "coral"),
    ("Euphyllia glabrescens", "Torch coral", "coral"),
    ("Plerogyra sinuosa", "Bubble coral", "coral"),
    ("Tubastraea coccinea", "Orange cup coral", "coral"),
    ("Heliopora coerulea", "Blue coral", "coral"),
    ("Millepora dichotoma", "Net fire coral", "coral"),
    ("Isopora palifera", "Catch bowl coral", "coral"),
    ("Hydnophora exesa", "Horn coral", "coral"),
    ("Leptoseris mycetoseroides", "Leptoseris mycetoseroides", "coral"),
    # Soft corals and sea fans
    ("Sarcophyton glaucum", "Toadstool leather coral", "soft coral"),
    ("Sinularia flexibilis", "Spaghetti finger leather coral", "soft coral"),
    ("Lobophytum pauciflorum", "Devil's hand leather coral", "soft coral"),
    ("Dendronephthya hemprichi", "Carnation tree coral", "soft coral"),
    ("Xenia umbellata", "Pulsing xenia", "soft coral"),
    ("Tubipora musica", "Organ pipe coral", "soft coral"),
    ("Annella mollis", "Giant sea fan", "sea fan"),
    ("Melithaea ochracea", "Knotted fan coral", "sea fan"),
    ("Cirrhipathes anguina", "Whip coral", "sea fan"),
    ("Antipathes dichotoma", "Black coral", "sea fan"),
    ("Junceella fragilis", "Sea whip", "sea fan"),
    # Anemones
    ("Heteractis magnifica", "Magnificent sea anemone", "anemone"),
    ("Stichodactyla gigantea", "Giant carpet anemone", "anemone"),
    ("Stichodactyla haddoni", "Haddon's sea anemone", "anemone"),
    ("Entacmaea quadricolor", "Bubble-tip anemone", "anemone"),
    ("Macrodactyla doreensis", "Long tentacle anemone", "anemone"),
    ("Cerianthus filiformis", "Tube anemone", "anemone"),
    # Other invertebrates commonly logged
    ("Tridacna gigas", "Giant clam", "fish"),
    ("Tridacna maxima", "Maxima clam", "fish"),
    ("Acanthaster planci", "Crown-of-thorns starfish", "fish"),
    ("Linckia laevigata", "Blue sea star", "fish"),
    ("Protoreaster nodosus", "Horned sea star", "fish"),
    ("Diadema setosum", "Long-spined sea urchin", "fish"),
    ("Thelenota ananas", "Prickly redfish", "fish"),
    ("Bohadschia argus", "Leopard sea cucumber", "fish"),
    ("Spirobranchus giganteus", "Christmas tree worm", "fish"),
    ("Xestospongia testudinaria", "Barrel sponge", "fish"),
    # Algae and seagrass
    ("Halimeda opuntia", "Halimeda", "algae"),
    ("Caulerpa racemosa", "Sea grapes", "algae"),
    ("Sargassum ilicifolium", "Sargassum", "algae"),
    ("Padina pavonica", "Peacock's tail", "algae"),
    ("Turbinaria ornata", "Turbinaria ornata", "algae"),
    ("Dictyota dichotoma", "Forked ribbons", "algae"),
    ("Thalassia hemprichii", "Sickle seagrass", "algae"),
    ("Enhalus acoroides", "Tape seagrass", "algae"),
    ("Halophila ovalis", "Paddle weed", "algae"),
]

RANKS = ["kingdom", "phylum", "class", "order", "family", "genus", "species"]


def get(url: str):
    req = urllib.request.Request(url, headers={"User-Agent": "ReefChronicle taxa builder"})
    with urllib.request.urlopen(req, timeout=30) as resp:
        if resp.status == 204:
            return None
        return json.loads(resp.read().decode("utf-8"))


def flatten_classification(node: dict) -> dict[str, str]:
    out: dict[str, str] = {}
    while node:
        rank = (node.get("rank") or "").lower()
        if rank in RANKS:
            out[rank] = node.get("scientificname", "")
        node = node.get("child") or {}
    return out


def resolve(name: str) -> dict | None:
    q = urllib.parse.quote(name)
    records = get(f"{WORMS}/AphiaRecordsByName/{q}?like=false&marine_only=true")
    if not records:
        return None
    accepted = [r for r in records if r.get("status") == "accepted"] or records
    record = accepted[0]
    if record.get("status") != "accepted" and record.get("valid_AphiaID"):
        record = get(f"{WORMS}/AphiaRecordByAphiaID/{record['valid_AphiaID']}") or record
    classification = get(f"{WORMS}/AphiaClassificationByAphiaID/{record['AphiaID']}")
    ranks = flatten_classification(classification or {})
    return {"record": record, "ranks": ranks}


def main() -> int:
    taxa = []
    failures = []
    for i, (name, common, category) in enumerate(CANDIDATES, 1):
        try:
            resolved = resolve(name)
        except Exception as exc:
            resolved = None
            print(f"[{i}] {name}: error {exc}", file=sys.stderr)
        if not resolved:
            failures.append(name)
            print(f"[{i}] {name}: not found", file=sys.stderr)
            continue
        record, ranks = resolved["record"], resolved["ranks"]
        entry = {
            "scientific_name": record["scientificname"],
            "queried_name": name,
            "rank": (record.get("rank") or "Species").lower(),
            "aphia_id": record["AphiaID"],
            "authority": record.get("authority"),
            "status": record.get("status"),
            "common_names": [{"name": common, "language": "en", "source": "curated"}],
            "category": category,
            **{r: ranks.get(r) for r in RANKS},
            "source": {
                "provider": "WoRMS",
                "url": record.get("url"),
                "license": "CC BY 4.0",
            },
        }
        taxa.append(entry)
        print(f"[{i}] {record['scientificname']} ({record['AphiaID']})", file=sys.stderr)
        time.sleep(0.15)

    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(
        json.dumps(
            {
                "version": 1,
                "description": "Curated reef taxon candidates for zero-shot taxonomy "
                "classification. Names, AphiaIDs and classification come from WoRMS "
                "(https://www.marinespecies.org, CC BY 4.0). Common names are curated "
                "English names for display only. Runtime enrichment from WoRMS/OBIS is "
                "authoritative; this file is a candidate list, not a field guide.",
                "retrieved_at": datetime.now(UTC).isoformat(timespec="seconds"),
                "ranks": RANKS,
                "taxa": taxa,
            },
            indent=1,
            ensure_ascii=False,
        )
        + "\n"
    )
    print(
        f"wrote {len(taxa)} taxa to {OUT}; {len(failures)} unresolved: {failures}", file=sys.stderr
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
