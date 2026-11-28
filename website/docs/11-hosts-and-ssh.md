# Hosts and SSH

## SSH

RepoTailor connects over SSH itself, with the keys and `known_hosts` file in `~/.ssh` and your SSH agent. It reads the usual parts of `~/.ssh/config`. Passphrases are asked once and kept in the system keychain. If a host key changes, RepoTailor never trusts it automatically: it shows both fingerprints and asks.

Generate or import keys in *Settings, SSH*; copy the public key from there to your host.

## HTTPS

Tokens and passwords go to the system keychain. Prefer a personal access token with the narrowest scope that works.

## Pull requests and reviews

GitHub and GitLab work out of the box. Bitbucket (Cloud and Data Center), Azure DevOps (Services and Server) and Gitea or Forgejo are set up in *Settings, Git hosts*: add the host, then a token (kept in the keychain). Then you can list, read, comment on, review and create pull requests and see CI state from the app.
