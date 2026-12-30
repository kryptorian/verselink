songbird 0.6.1 (https://github.com/serenity-rs/songbird, ISC licence, copyright the songbird contributors),
from crates.io, with these changes for VerseLink. Each is marked "VerseLink" in the code.

- `VoiceTick::arrived`: every voice packet as it came, or why it couldn't be opened. songbird drops those silently.
- A stream whose owner Discord hasn't named is tried with the keys of the people in the call; whose fits owns it.
- Packets that hold only padding are left out.
- Somebody who comes back within seconds isn't forgotten by the late clean-up.
- A voice server on 127.0.0.1 is reached without TLS, for our tests.
- `BUSY_NS`: how long sending and receiving took, for VerseLink's load display.
