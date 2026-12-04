# Google Drive sync: live checklist

The automated tests run against a local mock of Google's OAuth and Drive servers. They cannot prove that the real
Google accepts the requests. This checklist is the one live run, done by the owner with their own Google client and
account. Nothing here needs anyone else's keys, and nothing in the repository or in a release holds them.

## What you need first

1. A Google Cloud project of your own with the **Google Drive API** enabled.
2. An **OAuth consent screen** with scope `https://www.googleapis.com/auth/drive.file` only, and your own Google
   account in the **Test users** list.
3. An **OAuth client ID** of type **Desktop app**. Keep its client ID and client secret to yourself.

Two facts about the app being in **Testing** status:

- **Refresh tokens expire after 7 days.** After a week Notora shows "Sign in again: Google no longer accepts the
  saved sign-in" (this is the `invalid_grant` answer) and offers a **Sign in again** button. That is expected, not a
  bug. Publishing the Google app (home page and privacy policy on a verified domain) removes the limit later.
- Google shows a screen "Google hasn't verified this app". Choose **Advanced**, then continue. That is expected too.

## Build with your keys

Run this in a normal PowerShell window. You type the two values yourself: do not paste them into chat or a file, and do
not commit them. They exist only in this window.

```powershell
cd E:\OwnLauncher\projects\notora
$env:Path = [Environment]::GetEnvironmentVariable("Path","Machine") + ";" + [Environment]::GetEnvironmentVariable("Path","User")

$env:NOTORA_GOOGLE_CLIENT_ID = "PASTE-YOUR-CLIENT-ID-HERE"
$env:NOTORA_GOOGLE_CLIENT_SECRET = "PASTE-YOUR-CLIENT-SECRET-HERE"

npm ci
npx tauri build --no-bundle

# The keys are compiled in. Remove them from this window right away.
Remove-Item Env:NOTORA_GOOGLE_CLIENT_ID, Env:NOTORA_GOOGLE_CLIENT_SECRET
```

The exe is `src-tauri\target\release\Notora.exe`. A build made without the two variables still works, but its Sync
section says "Google Drive sync is not available in this build".

## Run it on a throwaway vault

This uses its own data folder and a new empty vault, so your real notes and settings are not touched.

```powershell
cd E:\OwnLauncher\projects\notora
$live = Join-Path $env:TEMP "notora-live"
New-Item -ItemType Directory -Force "$live\Live test" | Out-Null
Set-Content -Path "$live\Live test\Hello.md" -Value "# Hello`nFirst note.`n" -Encoding UTF8
$env:NOTORA_DATA_DIR = "$live\data"
.\src-tauri\target\release\Notora.exe --vault "$live\Live test"
```

The window opens on the vault `Live test`. Open **Settings → Sync** (or the cloud button in the left ribbon once
connected).

## The checks

Tick each one. If something differs, write down the exact message on screen.

| # | Do this | You should see |
|---|---------|----------------|
| 1 | Settings → Sync shows the privacy text and **Connect Google Drive** | The text starts "Your files go directly from this computer to your own Google Drive." No "not available" notice |
| 2 | Click **Connect Google Drive** | Your browser opens Google's sign-in. After you allow, the tab says "You can close this tab". Notora shows your email under **Account** |
| 3 | In Google's consent screen read the permissions | Only "See, edit, create and delete only the specific Google Drive files you use with this app" |
| 4 | Click **Back up now** | The status line counts files, then "Last sync: …". A history row appears with a number after the up arrow |
| 5 | Open drive.google.com | **My Drive → Notora → Live test** holds `Hello.md` as a plain Markdown file, a `.notora` folder with `settings.json`, and `.notora-sync.json` |
| 6 | Click **Back up now** again with no changes | A new history row with 0 uploaded, 0 downloaded |
| 7 | Edit `Hello.md` in Notora, wait 2 seconds, **Back up now** | 1 uploaded. On Drive, right-click `Hello.md` → Manage versions shows two versions |
| 8 | Second copy: in PowerShell run `New-Item -ItemType Directory -Force "$live\Second"`, then in Notora use the vault switcher to open that folder as a vault, go to Settings → Sync and click **Restore from Drive**, choose `Live test` | The vault `Second` fills with `Hello.md` and the settings, and Notora reopens it |
| 9 | In `Second` edit `Hello.md`, **Back up now**. Switch back to `Live test` (vault switcher) and **Back up now** | `Live test` downloads the new text (1 downloaded) |
| 10 | Conflict: edit `Hello.md` in `Live test` and **Back up now** only after also editing and backing up the same note in `Second` (edit both first, back up `Second`, then `Live test`) | A notice lists `Hello (conflict YYYY-MM-DD HHmm from Drive).md`. Both versions exist next to each other in the vault. Nothing was lost |
| 11 | Delete `Hello.md` in `Live test`, **Back up now** | On Drive the file is in the **Trash** (not permanently deleted) |
| 12 | Settings → Sync → interval **Every 15 minutes**, leave Notora open for 16 minutes | A history row marked "Scheduled" appears by itself |
| 13 | Turn the network off, **Back up now**, turn it on | The status says Offline, then a later run succeeds without clicking again |
| 14 | Add a pattern `Private` under **Do not sync**, create `Private\Secret.md`, **Back up now** | `Secret.md` is not on Drive |
| 15 | Click **Disconnect** | The account disappears. At https://myaccount.google.com/permissions Notora is gone. Your files on Drive stay |

### Restore checks (0.5.2): Restore never changes Drive

Do each in a fresh state: Back up now first, then change the local vault, then **Settings, Sync, Restore from Drive**, pick the Drive vault. A summary appears ("N files will be downloaded, M changed files will be replaced by the Drive version"), with the option **Keep my changed files**. After each one, look at drive.google.com: nothing there may have changed or moved to the Drive trash.

| # | Before Restore | After Restore |
|---|----------------|---------------|
| R1 | Back up one note, then delete it here | The note is back. It is still on Drive and not in the Drive trash |
| R2 | Back up two notes, delete one here | The deleted one is back, the other is untouched. Drive is unchanged |
| R3 | Back up two notes, delete both here | Both are back. Drive still has both |
| R4 | Back up a note, edit it here, do not back up | The note shows the Drive text again. Your edited text is in the vault trash. Drive is unchanged. With **Keep my changed files** ticked the edit stays |
| R5 | Delete 6 or more backed-up notes here, then Back up now | A question lists the count and asks before moving them to the Drive trash. Cancel leaves them on Drive; use Restore to bring them back |

The picker, the summary and every other dialog opened from Settings must appear on top of Settings.

Things that are good to look at while doing the above:

- **Secrets.** `cmdkey /list:Notora*` shows one entry `Notora/GoogleDrive/<your email>` while connected and none after
  Disconnect. No file in `$live` contains a token (`Select-String -Path "$live\*" -Pattern "ya29|1//" -Recurse`
  prints nothing).
- **Only app files are visible.** With the `drive.file` scope Notora sees only files it created. A file you drop into
  the Drive folder in the browser will not be picked up, by design. To change something "on the other side" use another
  vault (check 8 to 10) or Manage versions → Upload new version on a file Notora made.
- **Closing.** If a scheduled sync is due when you close the window, Notora syncs for at most 10 seconds first.

## Clean up

```powershell
Remove-Item -Recurse -Force "$env:TEMP\notora-live"
Remove-Item Env:NOTORA_DATA_DIR -ErrorAction SilentlyContinue
cmdkey /list:Notora*
# If an entry is left (only when you did not click Disconnect), remove it with the exact name shown, for example:
# cmdkey /delete:"Notora/GoogleDrive/you@example.com"
```

In Google Drive you can delete the folder **Notora** by hand when you are done.

## If sign-in fails

| Message in Notora | Usual cause |
|-------------------|-------------|
| "Google Drive sync is not available in this build" | The build was made without the two environment variables. Build again with them set |
| "Sign-in took too long" | The browser tab was left open for 5 minutes; try again |
| "The sign-in answer did not match the request" | Two sign-in tabs were open; close them and try once more |
| Google page: access blocked / not a test user | Your account is not in the Test users list of the consent screen |
| Google page: redirect_uri_mismatch | The client is not of type Desktop app |
| "Sign in again" after a week | Normal for a Testing-status app (7-day refresh token) |
