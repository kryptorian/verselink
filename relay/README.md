# VerseLink relay

Passes a squad's messages between VerseLink players, so that nobody has to connect to the host's PC and nobody
sees anybody's address. It can't read them: they are encrypted between the players' apps, and the keys are in the
invite link, which never reaches the relay. It stores and logs nothing itself. Cloudflare, who runs it for you, sees
IP addresses, times and sizes, as with any website.

[![Deploy to Cloudflare](https://deploy.workers.cloudflare.com/button)](https://deploy.workers.cloudflare.com/?url=https://github.com/kryptorian/verselink/tree/main/relay)

1. Make a free Cloudflare account. The relay is meant to fit the free plan, so you don't need a paid one.
2. Press the button above. Connect your GitHub, keep the project name `verselink-relay`, leave "Protect with Cloudflare
   Access" off, and press Deploy. It copies this folder to your own GitHub and starts it. (If you import the whole
   VerseLink repository instead, set Advanced settings, Path to `/relay`.)
3. Copy the address it gives you (`https://verselink-relay.….workers.dev`) into VerseLink: Squad page, "Our relay",
   then "Test and save".

Only the host needs this. Squadmates just open the invite link. The same steps with pictures are in VerseLink: Squad page,
"Our relay", "Show me how to set it up" (since 0.4.215).

**Only for you:** as it is, anyone who knows your relay's address can host a squad on it and use up your free
allowance. To stop that, add a secret named `HOST_KEY` with a long random text in Cloudflare (your Worker, its own Settings,
Variables and Secrets, Add, type Secret, then Deploy), and put the same text in VerseLink under "Relay key". Squadmates don't need it.

**On your PC, for testing:** `npm install`, then `npx wrangler dev --port 8790`, and use `http://127.0.0.1:8790`.

Unofficial community tool made by TCF. Not endorsed or supported by RSI or Cloud Imperium Games.
