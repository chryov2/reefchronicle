# Google Drive import (optional)

ReefChronicle can download dive videos from your Google Drive to this computer and import them
like local files. Drive is only a source: videos are saved to
`<library>/downloads/google-drive/` and all processing happens on that local copy. Access is
read-only (`drive.readonly`).

Local file import works without any of this.

## One-time setup (Google Cloud)

1. Open <https://console.cloud.google.com/>, create or pick a project.
2. **APIs & Services → Library**: enable the **Google Drive API**.
3. **APIs & Services → OAuth consent screen**: choose _External_, fill the app name, add your
   own Google account as a test user, and add the scope
   `https://www.googleapis.com/auth/drive.readonly`.
4. **APIs & Services → Credentials → Create credentials → OAuth client ID**, application type
   **Desktop app**. Copy the client ID and client secret. (Google documents desktop client
   secrets as non-confidential; they still belong only in your local `.env`.)
5. Add them to the repo-root `.env` (never commit it):

   ```sh
   REEFCHRONICLE_GOOGLE_CLIENT_ID=1234567890-abc.apps.googleusercontent.com
   REEFCHRONICLE_GOOGLE_CLIENT_SECRET=GOCSPX-...
   ```

6. Restart `pnpm dev:desktop`. In **Import footage → Import from Google Drive**, choose
   **Connect Google Drive**; a browser window asks for consent and returns to a loopback page.

## How it works

- OAuth 2.0 authorization code with PKCE and a `127.0.0.1` loopback redirect (RFC 8252).
- Tokens are stored in `<library>/google-drive.json` with owner-only permissions; they never
  reach the app window. **Disconnect** deletes them.
- Downloads stream to a `.part` file in chunks (constant memory, multi-gigabyte safe), are
  checked against the expected size, and are renamed only when complete. Cancelling a download
  deletes the partial file.
- The imported record keeps `source = GOOGLE_DRIVE` and `source_ref = <Drive file id>`.

## Verification status

The Drive boundary is covered by automated tests against a local fake Drive server (listing,
streaming download, size check, cancellation, bad tokens, file-name sanitising). It has **not**
been exercised against real Google servers in this repository because no OAuth client was
available during development.
