# Server of a team

`frc-server` is one small program with which a team shares projects. It keeps accounts, projects and every version that
somebody sent. The application works without it: a server is only needed to send changes and to get changes.

There is no work on the same project at the same moment. A person sends a version. If another person sent one before, the
application gets it first and merges the two.

## Run it

```sh
cargo build --release -p frc-server
frc-server --data /var/lib/frcdesign
```

| Option | Meaning |
|---|---|
| `--data <directory>` | Everything of the server is in this directory. Two servers cannot use the same one. |
| `--bind 127.0.0.1:8320` | Address. The standard one can be reached only from the same computer. |
| `--proxy <address>` | The reverse proxy runs on another computer with this address. |
| `--limit-gb 10` | Largest size of all versions together, with the trash |
| `--reset <login>` | Makes a code for a new password and ends. Stop the server first. |

At the first start the server writes the file `setup-code.txt` into the data directory. Enter this code in the application
at Settings → Team → "I have a code". The first account is the administrator, and the file is deleted.

### HTTPS

The server itself speaks plain HTTP. Put a reverse proxy with HTTPS in front of it (Caddy, nginx, a Cloudflare tunnel).
The application refuses `http://` for addresses that are not on this computer or in a private network. In a private
network it shows a warning, because everybody in the network could then read the password.

Example for Caddy:

```
frc.example.org {
    reverse_proxy 127.0.0.1:8320
}
```

The proxy must

- let bodies up to 40 MB through (nginx: `client_max_body_size 40m`; the standard of 1 MB is too small),
- add the address of the person as the **last** one in `X-Forwarded-For`, as Caddy and nginx
  (`$proxy_add_x_forwarded_for`) do. Without it, all people share one limit for wrong passwords,
- not ask for another sign-in of its own: the application cannot answer it.

### As a service

Example for systemd. The server needs no rights other than its directory.

```ini
[Service]
ExecStart=/usr/local/bin/frc-server --data /var/lib/frcdesign
DynamicUser=yes
StateDirectory=frcdesign
ProtectSystem=strict
ProtectHome=yes
NoNewPrivileges=yes
MemoryMax=1G
Restart=on-failure

[Install]
WantedBy=multi-user.target
```

## What an administrator does

- **Invite**: Settings → Team → Accounts makes a code for one person. It works once and for 14 days. The server stores
  only a hash, so nobody can look at the code again.
- **Forgotten password**: the same window makes a code for a new password, valid for one day. The other sessions of the
  account end. If the only administrator forgot the password, use `--reset` on the server.
- **A person leaves**: switch the account off. Its sessions end at once; the versions keep the name.
- **Update**: replace the program and start it again. Update the server before the applications when the format of
  projects changes; an old server refuses a newer project with a clear text.

Roles in a project:

| Role | Can do |
|---|---|
| read | open the project, see all versions |
| edit | also send versions |
| manage | also change the members, delete the project and bring it back |

An administrator has the role "manage" in every project. The person who shares a project has it too.

## Backup

Copy the data directory. A copy while the server runs is correct: each file is written completely and then renamed, and
a version counts only when its last file exists. To restore, stop the server, put the copy in the place of the directory
and start it. The files have hashes of passwords, so keep the copy private.

A deleted project goes into `trash/` and stays there. The server never deletes it. To free the space, delete its
directory in `trash/` while the server is stopped.

## What is on the server and what is not

A version has the design: parts, assemblies, joints, wires, notes. It has **no** CAD files. Files of makers and imported
STEP files of the team are only references with a hash. The application shows which files a person does not have.

## Security

- Passwords: Argon2id with a salt; at least 10 characters. Sessions and codes: random (256 and 100 bits), stored as
  SHA-256. A session ends after 90 days without use.
- Limits in 15 minutes: 6 wrong passwords for one name from one address, 40 from one address, 100 for one name. An
  attacker with many addresses can use up the last limit and so stop sign-ins of this person for 15 minutes; open
  sessions go on.
- Every request except `hello`, `login` and `register` needs a session. A project without a role for the person looks as
  if it does not exist.
- Uploads are opened, examined and packed again before they are stored. A project can have 100 MB when it is unpacked.
- The log has names for signing in, addresses and project IDs. It has no passwords, tokens, codes or content.
- All members trust the administrator: an administrator can read every project.
- Not done: a second factor, encryption of the data directory, a signed list of who changed what.
