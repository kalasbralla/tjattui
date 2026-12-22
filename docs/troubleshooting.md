# Troubleshooting

The setup prints the error after `failed:`. The running client shows it in the header after
`down:`, and tries again each 5 seconds.

## Connection

| Message | Cause | Fix |
| --- | --- | --- |
| `the server answered with HTTP, not the weechat relay protocol` | A `tcp://` address reached a web server or a proxy. Or the relay is not of the type `weechat`. Older builds showed this as `bad message length 1213486160`, which is the bytes `HTTP` read as a number. | Use the `ws://` or `wss://` address of the proxy. Make the relay with `/relay add weechat <port>`, not `api`. |
| `no answer: use tls:// if the relay was made with tls.` or `the relay uses TLS` | The relay was made with TLS (`/relay add tls.weechat ...`), and the address starts with `tcp://`. | Run `tjattui setup` and give the `tls://` address. |
| `TLS handshake timed out` | The address starts with `tls://`, but the relay has no TLS. | Use `tcp://`, or make a relay with TLS: see [TLS in WeeChat](relay.md#tls-in-weechat). |
| `unknown certificate` | No known authority signed the certificate for this address. This is normal for a certificate that you made yourself. | Run `tjattui setup`, compare the fingerprint and accept it. Then start tjattui again. Do not accept it if the setup warns about a wrong name or date that you cannot explain. |
| `new certificate` | The relay has a different certificate than the one of `tls_fingerprint`, which you accepted before. | If you made a new certificate, run `tjattui setup` and then start tjattui again. If not, another machine can be between you and the relay: do not accept it. |
| `handshake timed out: is it a weechat relay?` | The port is open, but no WeeChat relay answers there in 10 seconds. | Give the port of a `weechat` relay. Look at `/relay listrelay` in WeeChat. |
| `relay closed the connection after init (wrong password?)` | The password is not correct. | Run `tjattui setup` and give the password of `relay.network.password`. |
| `relay and tjattui have no password hash algorithm in common` | `relay.network.password_hash_algo` allows no algorithm. | `/set relay.network.password_hash_algo "*"` in WeeChat. |
| `relay asks for TOTP, which tjattui does not support` | The relay has a TOTP secret. | `/unset relay.network.totp_secret` in WeeChat, or use a relay without TOTP. |
| `connect to tcp://...: Connection refused` | No program listens on this address and port. | Make sure that WeeChat runs and that `/relay listrelay` shows the port. Look at `relay.network.bind_address` and at your firewall. |
| `the address must end with a port` | A `tcp://` or `tls://` address has no port, or something after it. | Give `<host>:<port>`, with no path. |
| `connect timed out` | The host did not answer in 10 seconds. | Make sure that the host name and the port are correct and that a firewall does not drop the connection. |
| `no relay url` or `no password` | The config has no `url` or no `password_command`. Or there is no config and tjattui did not start in a terminal. | Run `tjattui setup`, or set `TJATTUI_URL` and `TJATTUI_PASSWORD`. |
| `relay url must start with tcp://, tls://, ws:// or wss://` | `url` in the config has a different form. | Run `tjattui setup`, which changes `http://` and `https://` addresses for you. |

## Look

| Problem | Cause | Fix |
| --- | --- | --- |
| Images show as coarse blocks. | The terminal has no sixel and no kitty graphics protocol. | Use a terminal with one of them, for example foot, kitty or WezTerm. |
| Icons show as boxes or wrong signs. | The font of the terminal is not a Nerd Font. | Install a [Nerd Font](https://www.nerdfonts.com), or set `nerd_icons = false` in `[ui]` (also on the `F1` page). |
| Colors look flat or wrong. | The terminal has no true color. | Use a terminal with 24-bit color. |
| A change on the `F1` page is gone after a restart. | The config file is read-only, for example from the Nix store. | Set the key in the source of the file. |
| YouTube links have no card or do not play. | `yt-dlp` or `mpv` is not on the `PATH`. | Install the tools of the table in [Install](../README.md#from-source). |

If your problem is not here, open an
[issue](https://github.com/kalasbralla/tjattui/issues/new/choose). Do not put your relay
password in it.
