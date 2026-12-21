# Security

## Report a problem

Do not open a public issue for a security problem.

Report it privately with GitHub:

1. Open the [Security tab](https://github.com/kalasbralla/tjattui/security) of the repo.
2. Select **Report a vulnerability**.
3. Tell what you found, how to cause it, and which version or commit you used.

Do not put a real relay password or a real relay address in the report.

This is a small project with one maintainer. You get an answer as soon as possible. A fix
goes to `main` first, and the [changelog](CHANGELOG.md) names it.

## Supported versions

Only the newest release and the `main` branch get fixes.

## What you must know when you use tjattui

### Previews download links that other people post

The client downloads a preview for the newest links of the open buffer, without a question.
Thus the site of a link sees your IP address and the User-Agent `tjattui/<version>`. Links of
video sites go to `yt-dlp`. Video files go to `ffmpeg` and `ffprobe`.

The client has these limits:

- Previews do not go to private, loopback or link-local addresses, also not after a redirect.
- An image download is at most 8 MiB. The client reads only the first 512 KiB of a web page.
- Only 4 previews load at the same time.
- `ffmpeg` and `ffprobe` accept only HTTP and known video formats.

A link that goes around one of these limits is a security problem. Report it.

### The relay password is sent as plain text

tjattui supports only plain password auth of the WeeChat relay, and it has no TLS over
`tcp://`.

- Use `tcp://` only on the same machine, on a private network or over a VPN.
- Over the internet, put the relay behind a TLS proxy and use its `wss://` address.
- TOTP is not supported.

### Where the password is kept

- The password is never in `config.toml`. The client gets it from `password_command` or from
  `TJATTUI_PASSWORD`.
- `tjattui setup` writes the password to the file `password` next to the config, with mode
  600. It is not encrypted. If you do not want this, set `password_command` to the command
  of your password manager and delete the file.

### The relay is trusted

The client shows what the relay sends. The decoder limits the frame size, the inflated size
and the nesting depth of a message. A relay message that makes the client stop or use too
much memory is a bug. Report it.

### Text that you copy

A drag in the chat copies text to the clipboard of the terminal with OSC 52.

## This project is AI-coded

AI coding agents wrote all code of this repo. A human reviews each change. Read the code
before you use it where security is important.
