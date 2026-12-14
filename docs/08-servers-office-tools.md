# Servers and office tools

Link a project to a server to back up, check, pull, compare and upload files.

## Two parts

- **Connector** (Settings → Connectors): one server login. Host, port, user, protocol (SSH, SFTP, FTP), key or password. One server can serve many projects. Click a row to edit, test or delete it.
- **Office server** (Settings → Projects → pick the project): the connector, the project's **remote root**, backup folder and ignore list.

Server path of a file = remote root + the file's path inside the project.
Example: remote root `/var/www/html/app`, local `F:/htdocs/app/api/login.php` → `/var/www/html/app/api/login.php`.

## SSH or SFTP

Both can check, pull, diff, upload, download a whole folder and compare the whole project.

| | SFTP | SSH |
| --- | --- | --- |
| Check many files | downloads each to compare | one `md5sum` for all |
| Full compare | lists folders, compares sizes, downloads only same-size files | one `find` piped to `md5sum` |
| Owner of uploaded files | the login user | set to the project root's owner |

Use SFTP with the site's own user (e.g. `siteuser`), as in `.vscode/sftp.json`. Add an SSH connector when you want more speed.

## Set up a project

1. **Add the server:** Settings → Connectors → **New connector**. Fill it in, **Save**, **Test connection**.
2. **Link the project:** Settings → Projects → pick the project → **Office server** → choose the **Server**, type the **Remote root**, **Save**.
3. **Or import:** **Import from .vscode** (shown when the project has `.vscode/sftp.json`). It reuses or adds the connector, saves any password encrypted, and fills the remote root and the ignore list. Once only: after that Mirai's settings rule.
4. **Check the path:** **Test** on the Server row, or right-click a file → **Diff with Server**.

## Ignore list

Names (`.git`, `node_modules`) or project paths (`assets/big`), comma separated. Full compare, folder download and the server browser skip them.

## Downloads

Right-click a file or folder → **Download from Server**. The status bar shows the progress (`Downloading vendor · 12 / 240`). Click it for the **Transfers** sheet: every downloaded or failed file, newest transfers first. Local copies are backed up before they are replaced.

## Safety

- **Upload gate:** agents prepare uploads with `office_prepare_upload`, then you approve each upload in a dialog; mirai-mcp has no direct upload tool.
- **Auto backup:** a worker's owned files are backed up before its task starts.
- **Office lock:** worker tasks must list their files and start only when each matches the server.
- No Mirai tool runs commands on the server, and file tools refuse paths outside the project's remote root.

## Passwords

Passwords are stored encrypted in `~/.mirai/secrets.db` (Windows DPAPI). Keys stay where they are; only the path is saved. Nothing is shown or logged.
