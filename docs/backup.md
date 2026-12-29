# Versions, team and backup

Three different things keep the work safe. None of them needs the others.

| Thing | Where | For |
|---|---|---|
| Versions | In the project folder on this computer | Go back, compare, merge |
| Team | On the [server of the team](server.md) | Share a project, see who changed what |
| Backup | In another folder or in Google Drive | The computer or its disk is lost |

## Versions

A save keeps a version when something changed. Menu → Versions shows them. There a person can write a note, compare
two versions in words and in 3D, bring one back (undo works) and merge a copy of the project from a teammate.
Versions with a note stay. Of the automatic ones the newest 40 stay,
and of older ones one for each day up to 60 days.

## Team

Settings → Team: enter the address of the server and sign in, or use a code. The button next to the name of the project
shows the state:

| State | What to do |
|---|---|
| Up to date | Nothing |
| Changes to send | Write a note and press Send changes |
| There is a newer version | Get changes |
| Changes on both sides | Get changes. Different items merge by themselves. For an item changed on both sides, choose mine or theirs. Then send |
| Offline | Work goes on. A version that was sent without a connection goes to the server later |

CAD files are never sent. The Team window lists the files that are not on this computer.

## Backup

Settings → Backup. Choose a folder on another disk or in a cloud. If Google Drive for desktop is installed, its folder is
offered; this is the simplest way. FRCDesign only looks if the folder is there and reads no other files in it.

- A copy is made after each save, and at an interval when there are changes that are not saved.
- The newest copies stay (the number is in the settings), and the last copy of each day for 30 days.
- A copy is one `.frcbackup` file with the date in UTC in its name. It has no CAD files.
- "Restore a copy" opens it as a new project. The present project is not replaced.
- A button at the top gives a warning when a copy failed or is too old.

### Google Drive without its program

**Not tested with Google itself**, only with a small server of the tests that answers like Google. Prefer the folder of
Google Drive for desktop.

The application has no client ID of its own. Make one, once for the whole team:

1. Open <https://console.cloud.google.com> and make a project.
2. Switch on the *Google Drive API* for the project.
3. Fill in the consent screen. The only scope is `drive.file`. Choose *Internal* if all persons are in one Google Workspace
   organisation. Otherwise choose *External* and add each person as a test user. While the state is *Testing*, Google ends the access after
   7 days, and each person must connect again; *In production* does not have this limit.
4. Make credentials of the type *OAuth client ID*, application type *Desktop app*.
5. Enter the client ID, and the client secret if there is one, at Settings → Backup → Google Drive without its program, and
   press Connect. The browser opens for the permission.

The secret and the access are kept in the key store of the system. With the scope `drive.file`, FRCDesign can see only the files that
it made. Old copies go to the trash of Google Drive.
