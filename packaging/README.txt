VerseLink @VERSION@ - portable (Windows 10/11, 64-bit)
================================================================

No install needed. Unzip this folder anywhere (for example Documents) and keep the files together.

Start
  Double-click "VerseLink.exe". Windows SmartScreen may warn because the app is not
  signed: click "More info" then "Run anyway". Windows may ask to allow it through the firewall
  the first time you host a squad session or turn on Tablet access (tick Private networks).

New in 0.4.281
  Squad commander: whoever hosts the squad leads it on foot, or hands it to somebody else (Squad page, Scenes, Squad orders).
  The commander presses an order or its key, or says "squad, attention": attention, at ease, salute, hold, follow me and
  more, to everybody or to one pilot. Their character says it. Everybody else gets a card, and their character only does
  the emote when they say yes. The commander sees who did it. Write your own orders, each with its words, emote and key.
  Host and squadmates both need this version. Turn on the Roleplay cards overlay to see the cards over the game.

New in 0.4.279
  Scenes: roleplay on foot with words and emotes together. Squad page, Scenes, tick "Scenes on".
  One key, one click or your own words ("hold", "I agree", "attention") and your character says a line and does the emote.
  When your Commander or somebody in the squad says "attention" or "hold position", a card comes up. Nothing happens until
  you say yes: your "Send the roleplay card" key, "do it", or a click. VerseLink never does an emote by itself.
  Build your own: what starts it, what your character says, and which of the game's emotes goes with it. Each character has
  its own set. With the local AI (best with Gemma) you describe a character, and it writes their lines and picks an emote,
  or says what you type the way they would.
  For the cards over the game, turn on the Roleplay cards overlay.

New in 0.4.277
  VerseLink asks before it sends your position. While your call for support is open and you type /showlocation, you get
  the question on the overlay, on Talk and on the Dashboard. Your key for "On my way" means yes, "Can't come" means no,
  or say "send my position". Without an answer nothing is sent. If you share with the whole squad already, it doesn't ask.
  One switch for all positions: Dashboard, Settings, Privacy, Share positions. Off means nobody gets yours.
  The About page lists everything that can leave your PC.

New in 0.4.276
  Roleplay cards: what your character sends changes every time now, with four times as many lines.
  The card shows both lines clearly: the one for you to say yourself, with your ship's numbers, and the one that goes out
  when you press the key. That one has no numbers and no place, because the game's data has to stay on your PC.

New in 0.4.272
  The compass overlay shows its readings again, small and always in the same place: distance, speed, arrival, and on a
  planet altitude, height above the ground and climb. The explaining text stays away unless you tick it under Overlays.
  Want even less? Tick "Only the name and the distance" there.

New in 0.4.271
  Mapping a planet goes on for 90 minutes after your last /showlocation, before it stopped after 20 without a word.
  After 20 minutes your copilot reminds you once; if mapping pauses, it says so, and the planet map shows it.
  The next /showlocation also puts right the ground that was measured since the last one.
  The map keeps 10,000 heights per planet instead of 3,000. When they are full, only heights on even ground go.
  Over the sea, heights count up to 1.5 km up, if there was sea just before.

New in 0.4.270
- Live terrain and the Exploration map no longer show water on a hill. Ground
  measured more than 12 m above the water you marked around it stands out as
  land, and the mapping mission's preview does the same.

New in 0.4.269
  Ask for takeoff, landing or undocking again within 3 minutes, and it is never the same talk: your pilot gets impatient,
  the station says what keeps it, for example the doors, and clears you a little later.
  Once you gain speed after asking to leave, the station sees that you got out and says goodbye.
  With Gemma as your local AI, it finds new words for both. You can switch that off under Squad, Landing.

New in 0.4.268
  Request takeoff, landing and undocking always end in an answer. The station also talks when the game doesn't name the place,
  and when the game doesn't take the request from apps. Then it tells you to press the game's own Alt+N.
  You can say it: hold your talk key and say "Command, request takeoff", "request landing" or "request undocking".
  Under the button you see what happened to your last request.

New in 0.4.267
  Overlays over the game: bars are no longer cut off on the right; one that doesn't fit its window gets smaller instead. Ship
  places that 0.4.264 or 0.4.265 saved far too big are taken from the OBS scene again by themselves, so the screen where you
  arrange them shows them right too, also when you start VerseLink while the game runs.

New in 0.4.266
  Overlays over the game fit the screen. Some games, or super resolution, switch the screen to a lower resolution when they
  start. Overlays arranged on the bigger desktop were far too big then, and some lay outside the screen. Now each one takes
  up the same part of the screen and keeps its corner, edge or middle, and they change back when you leave the game.
  "Use over the game too" and "Copy from over the game" do the same between an OBS scene and a screen of another shape, such
  as an ultrawide one. Press "Use over the game too" once more for ships you set up with 0.4.264 or 0.4.265.

New in 0.4.265
  The Waypoint compass over the game and in OBS is short now: where to turn, the name and how far it is. Speed, arrival,
  flight path and tips are off; "More figures" on the Overlays page brings them back. The app's own pages still show them all.

New in 0.4.264
  Overlay places for each ship. Overlays page > "OBS scene: one source" > "Places for": pick a ship or on foot and arrange its
  own modules. When you enter that ship, they move to their places there by themselves; ships without their own places use the
  usual ones. Put a screenshot of the cockpit behind the modules to see what they cover: the newest game screenshot, a picture
  you choose, or one pasted with Ctrl+V. It is kept for that ship on this PC and never shows in OBS.
  The overlays over the game do the same, for one monitor: "Use over the game too" copies the ship's places there, or press
  "Make places for ..." while you sit in the ship, on the Overlays page or on the screen where you move them. The link in OBS
  stays the same.

New in 0.4.263
  The Dashboard's Planet & waypoint panel uses its room: the planet grows with the panel, and goes below the compass and
  numbers when the panel is high, or beside them when it is wide. Before, it stayed small at the side.

New in 0.4.262
  Find a marker: a waypoint for something the game shows but gives no coordinates for, such as your mission objective.
  Press "Find a marker" (Trip page or Quick marks) or say "find the marker". Point your ship at the marker and type
  /showlocation, fly straight at it for ten seconds or longer, stop, type it again, and say or type how many kilometres away
  it is. It becomes your waypoint with distance, flight path and compass. It is a rough place: do it again closer by and the
  same waypoint moves. Works in space and on planets you calibrated.

New in 0.4.261
  Bases in their right place. Land near a base on your map and the app asks whether it is here: say "one" (or "base is here"
  at any time) and it moves to where you stand, buildings and all. If the app doesn't know where you landed, type
  /showlocation and it asks then. Right-click a spot on the Exploration map: "Move it to where I am", or "Move it on the map"
  and click the exact place. "Clear unnamed" in My spots takes off bases that never got a name, or only their grey buildings.
  "Undo last mark" takes each of these back.
  Name a spot by voice: save one by voice or key and the app asks what it is called. Say the name, it repeats what it
  understood, and only your yes keeps it. Needs the built-in recogniser; otherwise type it on the card. The switch is in
  Quick marks > Set keys.

New in 0.4.260
  One OBS source for all overlays: Overlays page > "OBS scene: one source". Pick the resolution of your stream, tick the
  modules you want, drag them where they belong and change their size, options, theme and how see-through they are. Paste the
  one link, http://127.0.0.1:8642/obs/scene, in OBS once; every change shows there right away. "Same places as over the game"
  copies your in-game layout. You can make more scenes, for example for another OBS scene or an upright video; each has its
  own link. Single overlays and the ones over the game have their own tabs on the same page.

New in 0.4.259
  OBS overlays: the links stay the same. Each overlay has one short link, for example http://127.0.0.1:8642/obs/ship, and what
  it shows is kept in VerseLink instead of in the link. Change an overlay's options or theme on the Overlays page and it
  changes in OBS too. After an update, open overlays load the new version by themselves. Sources with the older, longer links
  keep working. If another program or Windows has port 8642, the Overlays page says so, VerseLink takes the port back when it
  is free, and you can pick another port there. The Overlays page also remembers what you picked for each overlay.

New in 0.4.258
  Mapping mission: Exploration > Mission. Pick a place, how large an area and how fine. 1. The app leads you over it from
  waypoint to waypoint and measures the ground below your ship. 2. Click the water on the live preview: it runs over all the
  low ground that hangs together with it, higher ground stays land. Other low ground is asked about, and the water level can
  be moved. 3. Where two waters may meet, or nobody has been, "Fly there" makes it your next waypoint. 4. "Put it on the
  planet map" replaces the estimate there; what you painted yourself stays. Or click the planet map with the right mouse
  button: "Map the area around here". Fly lower than 3 km over the ground.

New in 0.4.257
  Black box: you decide whether a replay is saved. Gallery > Black box settings > "After a death, crash or lost ship":
  "Save it by itself" (as before), "Ask me first", or "Save nothing by itself, only when I save it". With "Ask me first" a
  small card shows "Save it", "Watch" and "Don't save"; what you haven't answered waits in the Gallery, marked "Not saved
  yet", and is gone when you close VerseLink. The newest 10 wait. Your own videos are never touched.

New in 0.4.256
  Missions: a spot near a mission's objective is now saved by the type of objective, such as "Delivery objective", with the
  mission in its note. After you land there the app asks what the ground is like (water, beach, sand, rock, grass, forest,
  snow or cave) instead of what place it is. It knows an objective by the quantum jump to the mission's own marker; if you
  flew there yourself, pick "My mission objective". A mission that names a real place still puts that place on the map.
  After any other landing the app asks straight away what is here: base, camp, cave, ore, wreck, enemy, location or nothing.
  Say "terrain sand" and so on to note the ground at any spot you are at. Ore spots now count as land on Nyx I's estimate.

New in 0.4.255
  Exploration, Nyx I: the estimated land and seas now go all around the planet, in our own rough drawing. It stays under
  the mist as uncharted ground until you go there; a click on such a place says "Uncharted, maybe water" or "maybe land".
  What you map corrects it: where you find land in an estimated sea, or water on estimated land, the estimate around that
  place changes to fit. Bases, camps, caves and ore you save count as land.
  Four more outposts line it up with your map: Covalex, Baltz's and Barraclough's Main Site and Rayari Embleton Hub.

New in 0.4.254
  Quantum jump height: the copilot says "High enough to jump" once when you climb past the height the quantum drive needs
  (Copilot page, Spoken alerts, "Quantum height"). The waypoint compass shows how much higher you must climb and lights up
  green when you are there: in the overlay, on the Dashboard and on the Trip page. Each can be switched off.
  Exploration, planet map seen from the side: your arrow now flies above the ground at your height, with a line down to
  the ground and a mark at the jump height. The way to your waypoint starts at that height too.

New in 0.4.253
  Exploration, planet map: in a ship you see your altitude and how much higher you must climb before the quantum drive can
  jump, as a bar in the corner and a ring around you. Both turn green when you are high enough, and the panel shows the
  drive's spool and calibration. Nyx I's jump height is known now: 8.9 km. If you ever jump from lower down than the app
  thought possible, it corrects itself.

New in 0.4.252
  The landing key knows when you are leaving. On your landing gear, or up to 3 minutes after lifting off, it asks for takeoff.
  In a docked ship that hasn't moved since you got in, it asks to undock. Otherwise it asks to land.
  Squad, Landing shows what it would ask for, with a button for the other one.

New in 0.4.251
  Talk to your station with "Relay command, ...". It also answers when the speech recogniser writes "relay comment" for it.
  The word "comment" by itself does nothing.
  New choice under Squad and setup, Your station: how exactly it wants to hear its name. Exact, Normal or Relaxed.
  On Discord the listening station now answers to "Command" and "Station" as well as to its own name, as it does in VerseLink.

New in 0.4.250
  Direct calls: once both accept, the microphone is open and you just talk. Only the other pilot hears it, and you can mute
  it any time. Quick calls and typed words go into the call too. Prefer the talk key? Switch the open microphone off under
  Squad and setup, "Hearing your squad". A headset is best. Both pilots need 0.4.250.
  Keys could stop working until VerseLink was started again: on a busy PC Windows switches the key watcher off without
  telling it. VerseLink now renews it every few seconds, and a microphone that doesn't open no longer blocks the talk key.
  On PCs where another program keeps key presses from VerseLink, it now finds them in a second way.
  Number pad keys work with Num Lock off and with Shift held. "Calls and keys" shows the last key VerseLink received, what it
  is for and why it failed. Missing neural voices, which every call needs, are now named on the Talk page too.
  Closing VerseLink takes you out of the squad at once, and joining again replaces your old entry. The host can press a pilot
  on the table to remove them. A direct call ends by itself soon after the other one is gone.
  New in a squad: your calls and voice go to the squad in VerseLink by themselves, and one button gives you a talk key.

New in 0.4.249
  Joining a squad needs nothing but the invite link: paste it under Squad, Squad and setup, "Join a friend" and press Join.
  Your name in the squad is your callsign, or a ready one such as "Pilot 482", and you can type another next to it. Before,
  joining stopped with "Enter your handle in the status form first". Hosting needs no name either.
  Hosts see who wants to join, with "Let in", at the top of every Squad tab and in the Dashboard's Squad panel. Your friend
  now waits up to ten minutes for it instead of three.

New in 0.4.248
  Squad, Talk: type something in the box under the table and press Enter or "Say it". Your character says it in your chosen
  voice, to whoever hears your calls. With "I need support" they say it together with your call for help. Command answers
  typed words just like spoken ones. In a squad, the host needs this version for that.
  Command says that nobody else is here only once. It says it again only after somebody was there and everybody has left.
  Its short answers vary now, and you can write your own: Squad and setup, Your station, "What it says".
  Dashboard: the Squad panel shows who is there, who needs support and who comes, with your answers as buttons, your quick
  calls with their keys, and a box to type what your character says. "Show on the Dashboard" on the Squad page brings it
  back and makes it large enough. It keeps its place while you are in a squad, also when you take a contract.

New in 0.4.247
  Exploration, Nyx I: ground you haven't been to shows an estimate of its seas, red highlands and green areas through the
  mist. It is our own rough drawing after the look of the planet on the game's star map and covers a bit under half of it.
  Ground you mapped always lies on top. The estimate lines up with your map by itself once you have saved an outpost that
  the star map names, such as Dohm's Complex or Nam's Hub; or turn it by hand under "This map", where you can also switch
  it off. Close to the ground it fades away.

New in 0.4.246
  Squad, command screen: Nyx's map in the Hologram look shows the real layout: Nyx I, Levski, the Glaciem Ring with its
  transit points, both gateways, the People's Service Stations and the QV Breaker Stations.

New in 0.4.245
  The squad's round table moves now: a radar beam, the station's globe, calm sound rings, sparks along the lines and orange
  rings from whoever asks for support. Pick what you want with the "Animations" button under the table: On, Only voices or
  Off, and with On each part by itself. The same settings are under Settings, Performance, and on the Boost page.
  Your choice counts also in Performance Mode. Until you pick, the table follows your other settings.

New in 0.4.244
  Squad page, Talk: your squad sits around the round table of the command screen's Roleplay look, with everybody's own
  picture, larger than before. Lines show who talks to whom: blue from each pilot to Command, gold from pilot to pilot in a
  direct call, green arrows from those who come to the one who needs help. A voice runs along its line while somebody speaks.
  The command screen's Roleplay look has the same lines and the pictures too. Press your own picture to change it.

New in 0.4.242
  Roleplay cards: let your chosen voice say the card to your squad. Press "Send with my voice" on the Squad page, a key you
  set, or say "send card" after push-to-talk. It goes where your calls go: only you, VerseLink, Discord or both.
  The card shows the exact words first. They leave out your numbers, your place and your ship, because RSI doesn't allow
  sharing those with other players. Nothing is sent by itself. A support card also opens a call for support.

New in 0.4.241
  Landing: while the station checks, it says "You will get access shortly, please hold on". For takeoff it says the same about
  your clearance.

New in 0.4.240
  Landing is a small conversation now. You request control, the station says it is checking for a landing position, and a few
  seconds later it grants one. You read it back, and it welcomes you once you are down. Takeoff works the same way.
  Ask again within a minute and a half, and it checks again. It is roleplay: the game doesn't tell apps whether it really has
  a place for you, so its own message counts.

New in 0.4.239
  Squad page, new tab "Landing": ask for landing or takeoff with a button or a key you choose. One press sends one request.
  VerseLink never sends it by itself when you arrive. The station you are at answers you, and only you hear it.
  Tick "Switch to the station when I arrive", and its control takes over from Command until you leave.
  Using the game's own key (Alt+N, or one you set in the game)? Then the game sends the request, and VerseLink only answers.
  Your squad never gets to know where you are. In a squad, Command stays the squad's voice.

New in 0.4.238
  Your kill counter moved from the Copilot page to the Squad page: a tab of its own, Kills, and a small counter on Talk.
  Say it: "I got a kill", "got two kills" or one of your own words. It listens during a contract, and now in a squad session too.
  Press it: give kills a key of their own, or let a call count one with the same press. "Target down" does from the start.
  Saying it and pressing it within a few seconds counts once. Only you see the number.

New in 0.4.237
  Black box replay: "Trim and save". Drag the two orange grips on the timeline, or set the start and end at the playhead
  (keys I and O) and move them by a tenth of a second. Play only that piece, then save it as a video.
  With your stats on it: the video looks as the replay does, with the stats, place and warnings you chose, and has its sound.
  Saving takes as long as the piece is, with the window open. Without stats it is copied at once, without losing quality.
  The result goes to your own footage folder and is listed under Your footage in the Gallery.
  Cutting now also works for MP4s that are written in fragments, such as OBS makes.

New in 0.4.236
  Gallery, "Test my recorder": you now press your shortcut in the game and VerseLink waits for the video. Before, it was
  pressed with VerseLink in front, and AMD Software then asked for Record Desktop. The result says whether VerseLink noticed
  your shortcut, and the settings explain when Record Desktop is needed.

New in 0.4.235
  Live terrain overlay: the 3D ground is smooth too. It is measured more often, bends evenly from height to height and
  follows the measured heights more closely. Its edges fade out evenly instead of in steps, and the lines of the same
  height run through the ground without corners.

New in 0.4.234
  Live terrain overlay: the side view of the heights is a smooth line now, measured more often, and a steep slope is no
  longer drawn blue like water. The number at the highest place stays the measured one. In small windows the title no
  longer runs into the readings.

New in 0.4.233
  Gallery, black box: a check at the top says what is ready and what isn't, with a button to fix it. "Test my recorder"
  presses your recorder's shortcut once and tells you in which folder the video turned up, or what to check.
  Gallery, Your footage: all your videos in one list, with pictures. Play, rename, cut out a piece without losing quality,
  move to your own folder, or delete (to the recycle bin). It also says where everything is saved.
  Choose your own folder for footage. New Star Citizen videos can stay with your recorder (as before), or be copied or moved
  there by themselves. Replays keep their video when you move or rename it here.
  Your recorder's own folder is now always looked in too, also when you chose another one.

New in 0.4.232
  Squad and setup has one clear choice of how you talk. VerseLink and Discord: your squad talks here, and the station passes
  things on to the people in the Discord channel and back. Only VerseLink: no bot. Only Discord: the bot says your calls and
  VerseLink plays no voices. Discord, as me: your own Discord microphone. And "Only me" to try it out. If your bot worked
  together with "My squad, in VerseLink" before, pick "VerseLink and Discord" now.
  People on Discord without VerseLink are part of the squad on Talk, on the command screen and in the overlays, marked with
  the Discord logo. What the station passes on for them has the mark too. Their voices aren't passed through.
  They can paste a /showlocation line into the chat of the voice channel, if you switch that on for your station. It asks them
  first, your squad sees the position for 10 minutes, and "Command, forget my position" takes it back.
  The copilot no longer speaks or comes up for the squad: the station tells you squad news in its own voice, with a switch
  under Hearing your squad. The local AI words what the station passes on only if you switch that on. A key can't start a
  squad call and the copilot at once any more.

New in 0.4.231
  The Squad page is new: squad, squad radio and roleplay in one place, in four parts.
  Talk: your squad as a ring around whoever asks for support. Who comes stands in the inner ring, joined to them; everybody
  else further out with their answer. Your quick calls with their keys on the left, your answers below, and on the right who
  hears your voice, a button to hold and talk, and what was said.
  Calls and keys: pick a call, then press its key or click it on the drawn keyboard. Number pad signs work too, "Give me a
  ready-made set" fills the free keys, and keys the game often uses are marked. 13 new calls for fighting, flying and roleplay.
  My character: voice, picture, radio sound and the roleplay cards, which were on the Copilot page.
  Squad and setup: host or join, who hears you, the Discord bot and your station.
  Direct calls: once somebody comes to you, or you to them, one of you asks for a direct call with a key or a button. Command
  isn't needed for it. The other one accepts, and you hear each other live while you hold your talk key.
  Distant chatter: the rest of the squad hears that two pilots talk, far away, with a word here and there. The host's PC
  makes the chatter and sends only that, so the full words go to nobody else, but both pilots see that scraps get through.
  Each player sets how loud it is, down to off, and the host can switch it off for the session.
  Only Command: talk to the station alone. The squad doesn't hear you; the station's answer is spoken to everybody.
  Overlay "Squad calls" (was "Support hails"): now also who comes, the direct call, and your quick calls while you hold
  your talk key.
  Everybody, the host too, needs 0.4.231 for direct calls without Command, the chatter and Only Command. The relay needs no
  update.

New in 0.4.229
  Squad command screen, Roleplay look without Performance Mode: the waves move smoothly while somebody speaks. The turning beam and
  the glow of the table took as much of the graphics card as the waves themselves and could hold them up; they now make room
  while somebody speaks, and take less the rest of the time. If the PC still can't keep up, the lighter waves take over within
  about two seconds. Record a test says which ones you got.

New in 0.4.228
  Radio speakers overlay: while nobody else is connected, it stayed on "Processing..." for about 25 seconds after you spoke to your station,
  and showed the station's answer only then. Now it says that the station heard you, and shows the answer while it is spoken.
  Record a test: counts your own words to the station too, gives a truer figure for the memory of the speech models, and
  lists which overlays are over the game.

New in 0.4.227
  Squad command screen, Roleplay look: the waves now also move in Performance Mode, in a lighter form that needs little of
  your PC, and only while somebody speaks. Before, they changed once when somebody started and then stood still.
  With animations switched off they still rest; "Let the waves move" below the table turns only them on.
  Where the full waves come too slowly, the screen changes to the lighter ones by itself.
  Record a test now also says how many pictures a second the waves got.

New in 0.4.226
  Squad command screen, Roleplay look: the waves move again whenever the station speaks. While you host and nobody else
  listens, the station now says its own lines, such as "Nobody can come right now"; before, the copilot read them and the
  screen didn't notice. In Performance Mode, or with animations off, the waves rest, and the screen now says so.
  Alone in the squad, you sit in front of the station and not behind its name.
  Record a test: press the numbers at the top of the command screen, then "Record a test". Use the radio, stop, and you get
  a text to copy: processor, memory and graphics card for VerseLink and for everything else, on average and at most, and how
  long the station took to answer. No names, no words, nothing from the game. It stays on your PC unless you send it.

New in 0.4.225
  The station answers your voice inside VerseLink, without Discord. Hold your talk key and start with its name, or just
  with "Command" or "Station": "Command, radio check", "Command, I need support", "Command, tell Viper to hold position".
  It answers aloud, and your whole squad hears it. "On my way" needs no name while somebody asks for support.
  Your squadmates only need the talk key: the host's PC understands them and speaks, if its station is on.
  Alone, or with nobody else listening yet, the station still hears you and answers whatever you say.
  Under your talk key you now see what it understood and whether it was for the station.
  It needs the neural voices and a speech recogniser, both on the Copilot page; the Squad radio page says if one is missing.
  Whoever talks in VerseLink now also hears what the bot says on Discord. You can switch that off.

New in 0.4.224
  Voice inside VerseLink, without Discord. On the Squad radio page, choose "My squad, in VerseLink" under who hears it.
  Your calls (in the voice you picked) and your own voice from the talk key then reach everybody in your squad session,
  with the radio effects. A message is sent when you let go of the key and can be up to 20 seconds long. Your bot on
  Discord stays as it was: it is another choice in the same list.
  "Your squad in VerseLink" on that page: hear your squad or not, how loud, mute somebody, and also play what the host's
  bot says on Discord if you aren't in the channel. People who talk on Discord themselves aren't heard in VerseLink.
  Without a bot, the host's station speaks in VerseLink.
  Private calls: on the Squad command screen, Command presses a pilot and connects them with another one. If both share
  their position, the nearest is first in the list. Both have to accept, with "On my way" or on that screen. Then each
  hears the other live while they hold their talk key, and nobody else does. "Can't come" says no, and either can hang up.
  Voices go through your squad session, and through your relay if you use one, never from PC to PC, and nothing is saved.
  Everybody, the host too, needs 0.4.224. The relay needs no update.

New in 0.4.223
  Squad command screen: press the numbers at the top to see what hosting takes of your PC, apart from the rest of
  VerseLink. Processor now, on average and at its highest, a curve of the last 10 minutes, memory and internet, then each
  job alone: the squad line, the Discord bot, understanding speech and the station's voice. Below that, VerseLink by
  program (itself, its window and overlays, the local AI engine), so you see what fills your memory, and how much the
  relay uses of Cloudflare's free day.
  The station now says who it is: "All wings, this is Command: ..." or "All wings, this is Terra Gateway station: ...".
  Give it its name on the Squad radio page; that page shows how it will open.

New in 0.4.222
  Squad command screen, Roleplay look: it moves while somebody talks. The speaker's badge lights up and grows with their
  voice, a wave runs from their seat to the station and the bars around it stand up. When Command speaks, the middle glows
  and the wave runs outwards to everybody. When nobody talks, the bars are low and still. It follows the radio's calls,
  your talk key, and people talking in the voice channel if the station listens there. The PC with the bot shows how loud
  they are; squadmates' PCs only get who is talking, so there the wave has an even rhythm. In Performance Mode, or with
  animations off, the speaker is only marked. "See an example" shows it without a squad. Everybody needs 0.4.222.

New in 0.4.221
  Fixed: the heart line on the Dashboard was flat while you were alive, if Settings > Vitals > Movement was on Still. The
  cards now always show heartbeats, with one small dot that follows them at your heart rate. A flat line only means that
  you are dead, or that there is no heart rate. "Cards, compact, always still" and Animations Off keep the dot away.

New in 0.4.220
  Squad command screen: star systems. Buttons over the map switch between Stanton, Pyro and Nyx. A system where somebody
  needs support is amber with their name, and a line tells you when a new call comes from a system you aren't looking at.
  One press goes there and shows who asked and who is nearest; pilots in other systems are marked "needs a jump".
  VerseLink knows the system from what the caller says or types ("I need support in Pyro"), from the planet they name, or
  from their shared position. If it doesn't know, the caller or Command picks it with one press, and the station tells all.
  Planets: Stanton's stand at their places from the start. Pyro's and Nyx's are in the right order, but where they stand is
  only a sketch until you calibrate them. Moons count as at their planet, so more distances can be told, marked "about".
  Effects: a turning light, glowing star, rings around a call, moving routes, radar and voice bars. In Performance Mode, or
  with animations off, nothing moves.

New in 0.4.219
  Squad command screen: a third look, Roleplay. It leaves every location out: no map, no radar, no distances and no
  waypoints. The squad sits around Command, grouped by what they answered, with the last thing each one said. In place of
  the nearest pilots there are ready lines that Command can say with one press. If you share your position, the button to
  stop stays in view.

New in 0.4.218
  Your vitals in six new designs: What needs you first, Precision dials, Readout rows, Liquid capsules, Honeycomb and
  Trends (the last 10 minutes of every value). All your earlier styles stay.
  The Vitals page now shows every card about your body and the air around you, starting with What needs you first: big
  cards with advice for whatever is low or dangerous, small ones for the rest. Pick another design at the top of the page;
  "Rings and lists" is the earlier look.
  The Vitals panel on the Dashboard shows the most important cards (health, heart, blood oxygen, water, food), and any
  other card only while it needs you. With the moving gauges, a line below them says the same. Settings > Vitals has the
  design, all cards or only these, and a switch for each card. Radiation and Intoxication start off, because the game may
  not report them; they still appear when it reports more than 0.
  The Body scan overlay has the same designs, and fills any size you give it.

New in 0.4.217
  Body scan: the pilot figure is gone. It showed nothing that the readings beside it don't already show, and the game
  doesn't report damage to legs, torso or arms. The twelve readings now use the whole panel and are bigger. The two
  versions are now a still one and one with a moving heartbeat (Settings > Vitals > Style), and the Body scan overlay
  comes 4 across, 3 across or 6 across.

New in 0.4.216
  The squad command screen is new. It always fits the window, from ultra-wide to phone, and follows when you change its size;
  only the lists scroll. Two looks: Hologram, a star system on a round table with everybody who shares a position, and
  Bridge, with a planet outside the window and four displays with a radar. The pictures stand still and are only drawn
  again when something changes. Pilots without a shared position aren't on the map or the radar; the list shows them with
  "no position". One press asks the nearest pilot to go or sets somebody as your waypoint. On a phone the lists are tabs.

New in 0.4.215
  A step-by-step guide for your own squad relay: Squad page, "Our relay", "Show me how to set it up". It has pictures,
  links that open the right Cloudflare pages, buttons that copy what you have to type, one that makes a relay key, and
  help when it doesn't work. "Test and save" now says what is wrong with the setup.

New in 0.4.214
  The dot on the small heartbeat of Performance Mode is much smaller.

New in 0.4.213
  Performance Mode has a small, simple heartbeat: a short line with one dot that follows it, faster when your heart beats
  faster. Only the dot moves. It is on the Vitals page, in Pilot vitals, and in the heart card of the Body scan on the
  Dashboard and in its overlay. When you are dead, every heartbeat in VerseLink is a flat red line at 0 bpm, with or
  without Performance Mode.

New in 0.4.212
  Squad command screen: open it from the Squad page. It shows everybody in your squad and your voice channel, who asked
  for support, who comes, waits or can't, what the station passed on, to whom, and whether it reached them. Two looks:
  Hologram table and Ship's bridge. "See an example" shows it without a squad. The host also sees what VerseLink takes of
  the PC. The host can put one squadmate at the station, who then sees and does the same, without the PC's load. Everybody
  else gets the map, the calls and who is nearest.
  Sharing your position is optional and off. Press "Position sharing is off", read what is sent, tick and agree; from then
  on each /showlocation you type goes to your squad for 10 minutes. It never updates by itself, and one press takes it
  back. With it, the screen ranks who is nearest to a call, Command can ask them with one press, and anyone can set the
  position as waypoint. Distances to somebody on a planet need that planet calibrated on your PC, unless you are both on it.
  Everyone in the squad needs 0.4.212 or newer.

New in 0.4.211
  Squads through your own relay. Nobody connects to your PC any more, no port is opened, and squadmates don't see each
  other's address: everyone connects outward to a small relay on your own free Cloudflare account. What passes is
  encrypted between the players' apps, so the relay can't read it; it does see addresses, times and sizes. Only the host
  sets it up, once: Squad page, "Our relay" (the steps are at https://github.com/kryptorian/verselink/tree/main/relay).
  Friends get one invite link, paste it on their Squad page and press Join. "New code" ends an old link. Everyone in the
  squad needs 0.4.211 or newer for this. Hosting over Tailscale or your home network works as before.

New in 0.4.210
  Body scan has a new, detailed suit, modelled in 3D for VerseLink: helmet with visor and hoses, armour plates, gloves with
  fingers, belt, boots and a backpack. There is now an animated version too: the pilot turns slowly and breathes, the
  heart beats at your heart rate, and a scan line passes over the suit. Settings > Vitals > Style has both, "Body scan,
  animated" and "Body scan, still". The Body scan overlay has the same choice (Animations). Performance Mode always uses
  the still one, and a PC that can't show 3D gets the still one too.

New in 0.4.209
  Safer squad hosting. VerseLink now only listens on the networks you tick when you host: Tailscale by itself, your home
  network if you want. Anyone with the code asks first and you press "Let in" or "No" (you can switch that off). Five
  wrong codes block an address for ten minutes, "New code" ends the old one, and you can close the session to new people.
  Calls straight from the internet are turned away, so forwarding port 8643 on your router no longer works: use Tailscale.
  Friends with an older VerseLink can still join; they press Join a second time after you let them in.

New in 0.4.208
  Live terrain overlay: the side view of the heights you flew over is back in small windows and in the Light look, where
  it was hidden. Overlays page, Live terrain, "Side view of the heights": small in the corner, large under the 3D view
  with heights and distances, only the side view without 3D (the least work for your PC), or off.

New in 0.4.207
  Body scan: one still picture with everything the game reports about you on foot. A figure lit up to your health, with
  lungs, heart, stomach and water in the colour of their value, and around it health, heart rate, blood oxygen, food,
  water, body temperature, intoxication, air, outside temperature, radiation, pressure and gravity. Nothing in it is
  animated. Pick it in Settings > Vitals > Style; Performance Mode uses it by itself. There is also a Body scan overlay
  (Overlays page) that shows only on foot. The game doesn't report injuries per limb or how full your suit's oxygen is.

New in 0.4.205
  Squad radio, experimental: the station always answers you. When you press your support call it answers you first, and
  then passes the call on. It no longer stays silent in test mode on "Only me", when you press again soon, or when you host
  a squad that may not use your bot. It also answers what you say with your talk key: "Command, radio check".

New in 0.4.204
  Squad radio, experimental: your own call for support is no longer offered to you when you ask by voice and your name in
  Discord isn't your callsign. The station now says your callsign, and you can enter your Discord name under Support hails,
  or press "That's me" on the call. New test mode there: your own calls are offered to you, so you can try the whole round
  alone, also without a bot or a squad.

New in 0.4.202
  Squad radio, experimental: when somebody told your station "Command, ignore me" and changes their mind, press "Listen
  again" next to their name on the Squad radio page. The bot tells them first, and hears them after that.

New in 0.4.201
  Squad radio, experimental: support hails. Ask for support by key, on the page or by voice ("Command, I need support").
  The station passes it on, and everybody answers "on my way", "hold on" or "can't come", by key, on the page or by voice.
  The station tells you who is on the way, or that nobody can come. While your call is open, type /showlocation: those who
  said they come get your position as their waypoint, and nobody else does. New "Support hails" overlay. This needs a squad
  session, or your bot in the voice channel. Everybody in the session needs 0.4.201. The creaks inside your ship are steadier.

New in 0.4.200
  Squad radio, experimental: more sounds inside your ship, each with its own slider: engine (even hum, fighter turbine, big
  freighter, old and rattling), air vents, thrusters, computer beeps, creaks and knocks, and crew talking. The alarm has its
  own slider too, in four kinds, behind urgent calls or behind everything you say. At zero it is silent. "Only the
  background" plays you what you set, without words.

New in 0.4.199
  Squad radio, experimental: your real voice (hold a key and talk) now shows what it does, on the Squad radio page and in
  the "Radio speakers" overlay: listening with your loudness, processing, on the air, or why it didn't go out. You can pick
  your microphone for it, and it no longer takes a virtual cable by itself. A quiet microphone, or a short gap in its sound
  while the PC is busy, no longer loses the message.

New in 0.4.198
  Squad radio, experimental: add your own picture on the Squad radio page. Move it and zoom, and it shows with your
  callsign in the overlay while you speak. It replaces the hologram faces of 0.4.197. The station, and anyone without a
  picture, gets a voice wave. Your picture goes to the players in your squad session, and is kept on their PCs for the next
  time. Untick "Share my picture with my squad" to keep it to yourself. You can block or remove anyone's picture. The
  overlay is now called "Radio speakers". It is optional, and you can switch off the pictures or the words.

New in 0.4.197
  Squad radio, experimental: a new overlay, "Radio faces" (Overlays page). While somebody speaks on the radio, a hologram
  face moves with the voice, next to the name and the words: you, squadmates who use your bot, and the station. If your
  station listens in the voice channel, it also shows who is talking there. Pick your face and the station's on the Squad
  radio page: headset, flight helmet, officer's cap, goggles, android or no gear, in six colours. Squadmates bring their own.

New in 0.4.196
  Squad radio: the listening bot missed people. If Discord didn't tell it whose sound it was, it heard nothing of them, and
  words could come out torn. Both are fixed, and it joins again by itself if it can't open the sound.
  Your station shows live what the bot hears: whose sound arrives, whose microphone is off, and why a message wasn't passed
  on. "Show the words it hears" adds what the recogniser understood. The bot tells the channel first; the words are only on
  that page, are never saved, and are gone when the bot leaves.
  Squad radio, experimental: four radio effects, each with its own strength. Key clicks and hiss, a weak signal with static
  and dropouts, a helmet with breathing, and a cockpit (or wind, on foot) in the background. There is one set for "in ship"
  and one for "on foot"; you switch on the page or with a key. If you like, the kind of call adds an alarm or a weak signal.
  Your real voice: hold a key and talk, and your bot says it in the Discord channel with these effects when you let go.
  Squadmates in your squad session can do the same through your bot. Mute yourself in Discord meanwhile, or your friends
  hear you twice. Your voice is saved nowhere.

New in 0.4.195
  Squad radio, experimental: expressive voices. Besides the built-in Kokoro voices you can let CosyVoice 3 or CosyVoice
  300M Instruct speak your calls, from a server that you run yourself (Squad radio page > Voice engine; the steps are in
  cosyvoice\COSYVOICE.txt). Pick one emotion for every line (calm, tactical, urgent or damaged), or let the AI direct:
  lines it writes then bring their own emotion, a hint how they sound, and a [sigh], [cough] or [quick_breath] here and
  there. If the server is slow or off, Kokoro says the line. Nothing from the game decides how a line sounds.

New in 0.4.194
  Squad radio, experimental: your station can listen in the voice channel. Say its name first, "Command, tell Viper to hold
  position", and your bot passes the message on to everybody. Speech becomes text on your PC, with the recogniser from the
  Copilot page (Parakeet or Nemotron hear the name best), and the local AI (best Gemma) words it. If the AI changes what was
  said, or there is none, the station repeats what it heard. The bot tells everybody in the channel first and greets those
  who come later; "Command, ignore me" makes it stop hearing you. Nothing is recorded or saved. Only switch it on if
  everybody in the channel agrees. Discord doesn't officially support bots that hear a channel, so this may stop working.

New in 0.4.193
  Squad radio, experimental: your calls can come out of your own Discord microphone, together with your real voice, so
  your friends hear them from you. No bot is needed. It uses the free VB-CABLE (vb-audio.com/Cable), which you install
  yourself; the Squad radio page shows the steps. Only your microphone and the calls you press go into it, never the
  copilot. VerseLink must run for Discord to hear you that way, and it never signs in to your Discord account. Windows only.
  A command post or a station can answer your calls in its own voice: one answer to one call, ready-made, your own, or
  written by the local AI for you to read first. On Discord your bot says the answers, also to squadmates who use your bot.

New in 0.4.192
  Squad radio, experimental (Copilot page > Squad radio): radio calls on your own keys, such as "under attack", "need
  support", "on my way" or your own lines. One press says one line, in the voice and with the callsign you pick. Choose
  who hears it: only you, or your squad in a Discord voice channel. For Discord you make a free bot once and paste its
  key; the page shows how. VerseLink runs the bot itself while it is open. Friends in your squad session can send their
  own calls through your bot, if you allow it. Lines are ready-made for five characters, your own, or written by the local
  AI for you to read first. Nothing goes out by itself, and nothing from the game is ever put into a call.
  It needs the neural voices (Copilot page) on the PC that runs the bot.

New in 0.4.191
  Two more recognisers for voice commands: Parakeet and Nemotron, both by NVIDIA, both English and running on this PC.
  Pick one on the Copilot page under Speech recognition, then press Download (about 480 and 460 MB, once). They are
  better at whole sentences: questions, your own words and kill words. For short commands Moonshine is as good and far
  lighter: 190 MB of memory, against about 940 MB for Parakeet and 760 MB for Nemotron. Until the one you picked is
  downloaded, the app goes on with the one you had. Your taught voice stays when you switch.

New in 0.4.190
  Only one VerseLink runs at a time. Start it again while it is open, also from another folder or as another
  version, and it asks: "Show the one that's running", "Close it and start this one", or Cancel. The one that
  closes saves its recap first. Closing the window only hides VerseLink in the tray by the clock, which is how
  a second copy could start without you noticing.

New in 0.4.189
  Roleplay (Copilot page, off until you switch it on): when something happens to your ship or suit, a card over the
  game suggests what to say to the other pilots, with your real numbers, and how to act it. Three kinds: report your
  status, ask for support, give an order. Fill in your callsign, who you report to and your group, and pick a
  character: soldier, smuggler, rescue pilot, hauler, explorer, or describe your own. Press "Show the cards over the
  game" once, then place the card like any overlay. You read the card out yourself: nothing is sent to anyone.
  After push-to-talk, say "report card", "support card", "order card", "small talk card", "another line" or "close card".
  With the local AI (Gemma is best) a character you describe gets its own sayings, and "Let the local AI vary the
  wording" changes the lines. Wording that loses or changes a fact is thrown away and you get the ready-made line.

New in 0.4.188
  Kill words (Copilot page, off until you switch it on): while you track a contract, the copilot listens without a
  key for your words, such as "splash one" or "target down". Each one counts as a kill and gets a short "nice one".
  Anything else it ignores without a word. Choose your own words there; the count is also on the Dashboard's
  Contract panel, in Recap and in Stats. The sound is checked on this PC and thrown away.
  Clips: after 3 kills the copilot offers to keep a clip and names your recorder's key (Ctrl+Shift+S in AMD
  Software). VerseLink never presses that key in the game, because the game uses those keys too. To have it pressed
  for you, set F13 in the Gallery (Black box settings) and in AMD Software, then say "save clip" after a kill.
  Montage (Gallery > Make a montage): puts the kills from your saved clips into one video, with streak words, a kill
  counter, a title and your own music if you like. It plays once while it is made, so keep the window in view.

New in 0.4.187
  Exploration: the box for a new screenshot opens in the middle of the screen, no longer half behind the menu.

New in 0.4.186
  Contracts: the game sometimes sends an objective without its number, as in "Waves Defeated: %ls". VerseLink
  now leaves that code out, on every page, in overlays and in what the copilot says.

New in 0.4.185
  Black box: "Save the last minute" now finds the video your recorder saved with it, also when that video
  is only a few seconds long or was finished a little later. Before, it could be off by 3 seconds at most.
  If none is found, "Use the newest video" in the replay picks it with one press.
  Choosing the "Star Citizen" folder inside AMD's own folder no longer gives a warning.

New in 0.4.181
  Performance Mode, for PCs with little to spare while the game runs. Switch it on in Settings (first group) or on the
  Boost page. No animations, simple vitals, fewer updates a second on the Dashboard, and every overlay uses its light
  version. Your own choices stay saved and come back when you switch it off.
  Closed to the tray, the Dashboard stops drawing. Alerts, voice, overlays and your music go on.

New in 0.4.178
  Black box replay, new look: your own game footage fills the window and the stats lie on top of it.
  The drawn ship scene is gone. "Stats" chooses what shows and where (bottom, top, sides or off),
  "Graphs" chooses the lines under the video, and F or the last button is full screen.
  The timeline shows small pictures from your video, and the replay starts where your video starts.
  Without a video you see the stats only, and why no video was found.
  Away from a planet the height is no longer shown as a huge number, in replays and on the
  Dashboard. The replay has a Change video folder button.

New in 0.4.149
  Planets have a new Ground view, the first one you see: thick mist covers everything nobody has mapped, and the ground
  you have explored shows clearly through it, with a soft light around. The game gives heights only, so the colours of the
  ground are a guess. Ground that was measured at sea level is drawn as water there.
  Heatmap is one click away. Its colours are much stronger now, and a mapped area stays in one piece; in 0.4.148 it broke
  up into little specks.

New in 0.4.148
  Turning a planet on the map is much lighter on the computer, above all on a big screen. While it moves it is drawn a
  little coarser if your graphics card needs that, and sharp again as soon as you let go.
  Ground you haven't been to lies under haze now on every kind of planet: dust on rocky and barren worlds, clouds, sand
  or snow on the others. The border is uneven instead of a bright line, and the haze clears slowly when you open a planet
  or uncover new ground.
  Marked a station as a moon or planet by mistake? Pick it in the list above the map and change "This is a" in the box at
  the top right of the map. The app also asks first now before it turns a place into a moon or planet.

New in 0.4.146
  The glow around a big planet fades out softly now; it ended in a faint straight-edged box before.
  The light that wanders over the hologram stations also moves when Windows has its animations turned off. To stop it, set
  Animations to Off in the app's settings.

New in 0.4.145
  Stations on the space map are holograms now: simple see-through shapes with glowing edges, blue, and orange in Pyro. A
  band of light wanders over them.
  There are two sorts: a normal station, and an asteroid station that is built into a rock. The game doesn't tell which one
  it is, so every station starts as a normal one: click it on the map and pick "Asteroid station" under "This is a", or say
  "save asteroid station" when you save it.
  A friend with an older version sees a shared asteroid station as "Other" until they update.

New in 0.4.143
  The stars on the space map are smaller. From afar a star is a small point of light, also in Nyx, where few places are
  known yet and the map is closer. It grows as you zoom in on it, up to a full sun with its surface.

New in 0.4.142
  Flying through a jump point always ends at a jump point: you come out of the one that leads back. If you haven't
  found it yet, it stands at the edge of the system with a dashed ring and a question mark ("To Nyx ?"): only the
  route is known, not the place. Type /showlocation there and save it as a jump point, and the real one replaces it.
  These also open the way to every star system joined to the one you look at.
  Galaxy and star system are one zoom now: the star, its planets and the jump points stand in the same spot in both,
  and one view fades into the other, on the way in and out.

New in 0.4.141
  Stations and wrecks on the map of space are detailed models now: hull plating, lit windows, landing pads and
  trusses, or a freighter torn in two with bent ribs, burnt metal and plates drifting around it. The star of the
  system lights them and they cast real shadows. There are two kinds of station; its name decides which one a place
  gets and its colours. All our own shapes; they don't show how the place looks in the game.
  They are drawn on the graphics card, only when the map changes. Without WebGL 2 the simple drawings stay.

New in 0.4.140
  Galaxy: zoom out of the map of space, or press "Galaxy", and you see all star systems and the jump routes between
  them, in 3D. Drag to turn, the wheel zooms, a click flies in. The three open routes (Stanton, Pyro, Nyx) are drawn
  from the start, a fact typed in by hand; no star map is copied, and how the systems stand is our own drawing.
  Routes you jumped shine brighter, with lights moving along them (the app notices that the star system changes while
  you are in a ship). Jump points on your map, also those from friends, add their lines. "Add a line" puts in a star
  system or a route before you have been there. Your jumps stay on this PC and are never shared.
  Jump points: click one, then click it again or press "Fly through", and you fly through it into the other star
  system. The map comes out at the jump point there and zooms out. If the name doesn't say where it leads, the app
  asks once. The buttons beside "Galaxy" do the same without a jump point on your map.
  True sizes: stations, wrecks and jump points stay a small sign until you are close, and planets are only as big as
  they are. Zooming in stops when a place fills the map.
  The star has the name of its system, grows as you zoom in and shows its surface. It no longer disappears.

New in 0.4.139
  Map of space in 3D: press "3D" above the map, or drag with the right mouse button (or Shift and the left one),
  to look at the star system from the side and turn it. The round arrows, Orbit and N (back to straight above) are
  at the bottom right, as on the planets. A thin line shows how far a place is over or under the net.
  Fly in to a station, a wreck, an asteroid area or a jump point and turn around it: they are solid now. Our own
  drawings; they don't show how the place looks in the game.
  Jump points are a wide cloud drawn in by a small bright mouth. In Pyro they are orange, and so are the nebulas
  and the space dust there; in the other systems they are blue. From afar a jump point is a small light.
  Stations, wrecks and jump points are closer to true size next to each other (our estimate, the game gives no sizes).
  Zooming in with the wheel holds on to the place you began on, also when it lies far from the middle.
  Painting a field is always from straight above.

New in 0.4.138
  Exploration: pictures of places. Type /showlocation and press the game's own screenshot key. VerseLink sees the
  new picture and offers to put it on the map. It becomes a round pin, on planets and in the space view; move the
  mouse over it for the picture, what is there, the position and what you did there. Click it for more.
  Icons say what is at a place: kinds of trees, grass, swamp, water, mountain with or without snow, sand, rock,
  cave; in space asteroids, gas clouds, station, wreck, planet. "Show places with" above the map finds them.
  Gemma 4 can look at your pictures on your own PC, choose the icons and write a line about the place. It needs
  one more download (1 GB) and about 5 GB of memory while it looks. While you play it waits for "Describe with
  AI". It makes mistakes: dashed icons are the ones to confirm with a press, and in space that is all of them.
  Gallery: every screenshot shows where it was taken, if you typed /showlocation within 3 minutes of it, with "Put
  on the map". Otherwise you can pick its place on a planet yourself.
  Sharing: a file for friends can take the pictures along. "Cut" chooses the part that shows, so chat and player
  names stay out. Check every picture before you send it.
  "Post on Discord" sends a place with its picture, position and code to your channel, or to a channel of its own
  for places. You see the post first, and nothing is sent until you press Post. No heights, nothing from telemetry.
  The planet map opens in Heatmap. The Realistic look and painting forests, sand or swamps are gone; you can
  still mark water. What you painted before isn't deleted, only no longer shown.
  Space view: a station close to a planet now stands on the side where it really is when you zoom out. Before it
  could jump to the other side of the planet.

New in 0.4.137
  Exploration map, four looks (switch at the top of the map, on this PC only):
    Realistic: zoom in and the ground looks like from the air: forests, open forest, pines, palms, bushes,
    grass, sand, rock, snow, swamp, water, lava, buildings and cave entrances. Trees get fewer higher up, then
    come grass, rock and snow; swamps show only in the lowlands. That follows the heights you measured.
    Heatmap: colours by height, now also over painted ground (water stays).
    Height lines: green valleys to orange peaks with black lines of the same height.
    Simple 2D: flat colours, no mountains and no pictures. The least work for your PC.
  New to paint: open forest, pine forest and palms. Friends need 0.4.137 too to see those on a shared map.
  Ground you haven't been to lies under clouds and storms, on desert planets under a sandstorm, with a soft
  border. Rocky and barren worlds have no weather and stay dark. Simple 2D shows no weather.
  Mountains keep their shape while you zoom: a peak could shrink or get a hole. How close you can zoom in
  has a limit, further out where measured heights lie far apart.
  The map is drawn again only when something on it changes, so an open map at rest costs next to nothing.

New in 0.4.136
  Black box shortcut (Gallery): pick one from a list that you won't press by accident in the game, such as
  Ctrl+Alt+F10, or press your own. Set the same one in your recorder. Ctrl+Shift+S gets a warning: those
  keys are also held while you move.
  Video folder: "Change folder" is now beside it. Only the folder you choose is searched, and the Gallery
  says so when AMD Software saves somewhere else.
  Only videos that look like a recorder's (a date or the game's name in the file name, or in a Star
  Citizen folder) are attached by themselves. Any other can still be picked in the replay.
  Each replay you save says how: the button, your voice or the shortcut.

New in 0.4.135
  Map of space: much more room. The map is taller, the star, planets, moons and stations are drawn much
  smaller from afar and grow as you zoom in, and the orbits around the star are clear rings. From afar only
  the names stand on the map; the coordinates of a place show when you hover over it or zoom in.

New in 0.4.134
  Map of space: space you haven't been to lies under a slow haze of space dust, marked "Uncharted". It clears
  around the places you've been to and along your journeys, also while you travel, and a new place opens bit
  by bit. Painted fields clear it too. The dust stands still when Animations are switched Off.

New in 0.4.133
  Your spots remember what happened there: missions and objectives finished, kills that an objective counts
  ("Eliminate hostiles 3/5"; the game has no other count), how often you were attacked, downed or killed. Hover over a spot on the Exploration map, or open its Details in the list. It starts
  counting with this version, a mission counts while it's the tracked one, and it stays on this PC. The game
  doesn't say who attacked you; on foot a hard fall counts as an attack too.

New in 0.4.132
  Exploration map: type /showlocation and the map flies in to where you are, on a planet or in space (with
  "Automatic" switched on, below the map). Zoom out again with the mouse wheel; you stay in the middle until
  you drag the map. "Centre on me" does the same from anywhere: from the other side of the planet, from
  another planet or from the map of space it flies over and zooms in on you.
  Map of space: after /showlocation the page asks whether an asteroid field or a nebula is around you. Each
  yes paints it there and joins it with your last yes, a no marks where it ends, so the field grows into its
  real shape. "Paint a field" draws or rubs out by hand. Painted fields stay on this PC.

New in 0.4.131
  Planet map: the height colours now look like a relief map: deep teal for the lowest ground, then green,
  tan and brown, up to pale peaks. Each type of planet has its own: desert, ice and snow, volcanic, rocky,
  barren, ocean, city. The app knows the type of the known planets; change it under "Type" on the Exploration
  page. The button is called "Height colours" now (it was "Heatmap").

New in 0.4.130
  Planet map: only hills that clearly stand out get a number; where the ground really differs, round heights
  (like 1,000 m, 2,000 m) stand on the lines of the heatmap. All measured heights stay saved. Ground that hardly
  differs no longer uses all the colours of the heatmap.
  Click anywhere on the ground: a pin shows how high it is there. "Set waypoint here" keeps it as your waypoint.
  The spot you open and your waypoint show their height too.
  Turn the planet in 3D: drag with the right mouse button (or Shift and the left one) to walk around the place
  in the middle and to lean the view, or use the buttons at the bottom right. Orbit flies around it by itself,
  N goes back to the usual view.

New in 0.4.129
  Live terrain overlay: a scanning look. A curtain of light sweeps over the ground below your ship, waves run
  out over the land, new ground builds itself up from points to a net to solid ground, and hilltops get their
  height written. It is only a look: the game still tells just the height straight below you.
  Overlays page, Live terrain, Look: "Light" leaves the animations out and costs your PC the least.
  Heights count up from sea level (0). Until you mark water that is the game's own sea level. Type
  /showlocation at the water and press "I'm at the sea" (or "This is water") on the Exploration page, and
  every height on that planet counts from there.

New in 0.4.128
  Fixed: giant holes in the terrain. High over a planet the game gives the height over 0 instead of over
  the real ground; the app took that as ground. It now measures only below 3 km over the ground, and takes
  the wrong heights off your maps once, by itself.
  Fixed: ground you flew over stood like a wall in the empty map. Ground that isn't measured now lies about
  as high as the measured ground beside it, on the planet and in the live terrain overlay.
  Copy diagnostics lists the heights of the planet you look at.

New in 0.4.126
  Live terrain overlay (Overlays page): the ground rises under your ship while you fly low, all in blue,
  brighter where it is close to your height. It comes up by itself below about 3 km over the ground and
  hides the rest of the time. The game tells only the height straight below you, so the ground beside
  your line is worked out: fly back next to it and the two join into hills. It works without
  /showlocation; to keep the ground on your Exploration map, calibrate the planet and type it.
  Heatmap: the planet map colours the ground by height, from violet (low) to yellow and white (high), and
  fades the further a place is from a measured one. It takes the place of the guessed grass and forest.
  "This is water" (Exploration page, or say it): after /showlocation at a lake, river or sea, water
  fills the ground there that is about as low as you. Undo is under "Paint the ground".
  Fixed: in a 3D cave a point in the middle could be called "Entrance"; names no longer cover each other.

New in 0.4.125
  Exploration has its own page: the map, your saved spots and sharing moved there from Trip.
  Mountains stand up on the planet itself. Zoom in and the view leans until you look across them, with a
  line for every step in height. From afar they are drawn higher than they are; the bar under the map
  says how much. "3D" switches it on and off.
  Low flying maps hills fast: on a calibrated planet type /showlocation, fly low, and the app measures
  the ground under you about every 250 m. Type it again every few minutes to keep the way exact.
  Between your points the app guesses the ground (water, sand, grass, forest, rock, snow) from the
  heights, how steep it is and the kind of planet. What you paint always wins.
  Caves in 3D: press "I'm at a cave entrance", then type /showlocation every few steps. The app says how
  deep you are and joins the places to tunnels; "3D caves" shows them, to turn and look into.
  "Share this map" can also hold the places where you typed /showlocation, so friends map a planet
  together. Heights from a ship and the ground you flew over are never in it.
  Every saved spot in the list has "Ground here", to say what kind of area it is.

New in 0.4.124
  Planets and moons on the Trip page now open in the same wide map as the star system, with the stars
  behind. Drag turns the planet, the wheel zooms from the ground out to the star system and into the
  next planet. Ground you haven't been to is dark with a fine blue net; where you've been it's in colour.
  "Type" gives each planet its basic look: desert, green, ocean, ice, rock, lava and more.
  "Paint the ground" marks what is where: water, ice, sand, rock, grass, bushes, forest, swamp, lava or
  built-up. An island gets water all around, a peninsula lies along a coast. "Share this map" saves a
  file for friends; a friend's painted map goes under your own paint.
  Heights: /showlocation on a calibrated planet also notes how high you are. In a ship or vehicle sea
  level is known by itself; on foot press "I'm at the sea" once at the water. "Heights" shows hills and
  mountains with height lines. Well below the ground around you, the app asks whether it's a cave.
  Every spot has "Ground here": what the ground around it is and how far it reaches.
  Heights and the ground you uncovered stay on this PC. All drawings are ours, not the game's.

New in 0.4.123
  The space view on the Trip page is now a real space map: a wide, flat chart of the star system seen
  from above, with stars, a coordinate grid and X / Y / Z under every place, counted from the star like
  /showlocation. The bar below shows the coordinates under the pointer, yours, and how big a square is.
  Click a place: the map flies in, the place fades in, and a panel shows its coordinates, your note and
  screenshot. There you say what it is and set it as your waypoint. Click a planet to open its globe.
  New types: Planet, Moon, Nebula, Jump point and City, next to Station and Asteroid area. On a planet
  or moon, "This is a" at the top changes it; anything else moves to the space map with your spots.
  Asteroid areas and nebulas are huge: pick how far one reaches. Close to a wreck or another place inside,
  its rocks or clouds fill the background and pass by as you move.
  Fixed: a lone station (like People's Service Station Delta) was shown as a globe with "calibrate".
  Stations saved that way move to the space map by themselves. All drawings are ours, not the game's.

New in 0.4.122
  Explore the map on the Trip page like in old games. It starts dark and clears where you've been.
  Places: after a quantum trip your next /showlocation puts that place on the map with the game's name.
  A dashed ring means "about here", where the trip ended; type /showlocation at the place itself and it
  becomes exact. A list shows places you heard of but haven't mapped. "Discover places" switches it off.
  Ground: every /showlocation clears a patch, and flying on over a calibrated planet clears a strip,
  wider the higher you are. The app has no list of places of its own; it all comes from your trips.
  Zoom out of a planet to its star system; click a planet there, or zoom in on it, to open it. Planets
  are little globes, stations little stations; tiny from afar, drawn in full close up. New spot types:
  Station and Asteroid area (rocks around it). All drawings are ours, not the game's.
  In quantum the map shows the destination, the distance left and about where you are on the way, when
  the destination is on your map.
  Dragging moves only your view: the rings and grid now move along, and spots can't be moved.
  Fixed: Copy diagnostics did nothing after a position in space.

New in 0.4.121
  The map of space on the Trip page is live. Fly straight and type /showlocation twice, about 10
  seconds apart: the app then knows where you're heading and moves you along that line at your ship's
  speed. The orange line shows the way ahead with the times, and the text beside the map says which of
  your spots you'll pass. When the G meter shows that you turned or you stop and set off again, the map
  shows a circle you're somewhere in, and asks for a new /showlocation. It's all an estimate.
  Zoom with the mouse wheel, drag to look around; Fit or Centre on me brings you back.
  The globe overlay is a map of space too. In space and on foot it comes up at each /showlocation and
  fades out after 5 minutes; in a ship near a planet it stays. The Overlays page can change that.

New in 0.4.120
  The missile warning also says how many countermeasures you have left: "Missile incoming. 24 decoys and
  16 noise left." If you wrote your own text for it, add {countermeasures} where you want the counts.
  The game doesn't say what type of missile it is, so the warning can't either.
  Repair and restock reminder: a moment after you land, the copilot says what the ship needs: hull under
  85 percent, decoys or noise under half, missing missiles, low fuel. Decoys, noise and missiles are now
  in the pre-flight check too. The game gives no "missiles left" number: the app compares the weapons it
  lists with the most it has seen on that ship since the app started, so it can miss used missiles.
  Copilot > Spoken alerts > Repair and restock: switch it off, or press "When" to change the levels.

New in 0.4.119
  Shield warnings, now on as standard: one side low or down, all shields low or down, and back up. Low
  warnings keep 8 seconds apart. Quiet in NAV mode, with shields powered off, and while they charge up
  after that. Copilot > Spoken alerts > Shields: switch it off, or press "When" to change the levels.

New in 0.4.118
  Finding a waypoint in space: the app now learns which way your ship points and tells you where to turn,
  for example "42 degrees right, then 51 degrees up". Fly straight and type /showlocation twice, ten
  seconds apart; pull the nose up about 45 degrees without rolling, fly straight, type it once more.
  Then turn as told, without rolling, fly straight and type it again to check. Rolled, or it points
  wrong? Press "Find my direction again" or say "find my direction". It starts over after a quantum jump.
  Estimated flight path: how far you are and how long the rest takes at your ship's max speed. The game
  doesn't tell the max speed: type it on the Trip page, or the app uses the fastest it has seen.
  Long times read as years, weeks, days, hours and minutes, on screen and spoken.

New in 0.4.114
  The copilot's hologram head is no longer drawn too big on screens scaled above 100%.
  Lists and boxes that showed black text on black are readable again, in every theme.
  Black box: "Save the last minute" now finds the video you saved with your recorder up to 5 minutes
  before, and cuts the replay to the same minute. Before, it only found videos saved after it.
  If AMD Software or NVIDIA saves to another folder, VerseLink reads that folder from their settings.
  The Gallery shows where replays and videos are kept, the newest video found, and opens the folders.
  Your recorder's shortcut (Gallery > Black box settings): set the same one as in AMD Software. Press
  it in the game and both the video and the replay are saved. "Save the last minute" in VerseLink can
  press it for you, once, and only while VerseLink is the window in front, never into the game.
  New voice command: "save the last minute".

New in 0.4.111
  VerseDeck is now called VerseLink, with a new logo. Your settings, passphrase, layouts, saved spots
  and recaps are kept, and old shortcuts still open it. Windows sees a new program, so it may ask
  about the firewall again if you use Tablet access or host squad sessions: tick Private networks and
  press Allow. Spots shared from VerseDeck 0.4.109 and 0.4.110 can still be added, and the other way.
  "Are you sure?" questions now look like the rest of the app instead of a grey browser box, and the
  button says what it does. When something would be deleted, Cancel is the button that Enter presses.

New in 0.4.110
  Share a whole list (Trip page, Saved locations > Share a list): tick the spots, type the planet once
  for each group, and send the file yourself, for example on Discord. Your friend opens it with
  "Add shared spots", sees what's in it and picks. Spots of the same type within 200 m of one they
  have aren't ticked. No notes, screenshots or telemetry in the file. Needs 0.4.110 on both PCs.
  Markers in space: type /showlocation away from planets and save it, or say "save space marker". You
  get distance, degrees off course (from your last two /showlocation) and a map of space from above.
  The compass and map also show in space now, but only while your waypoint is a marker in space.
  Nearing a marker in space, the copilot says so, counts down and says "Cut engines now". You do it, or
  say "engines off": the app never does it by itself. It's an estimate, and rough in a quantum jump.
  Without engines the ship keeps drifting. Copilot > Spoken alerts > "Marker in space" changes it.

New in 0.4.109
  Map: near your waypoint (10 km) or a saved spot the globe changes to a flat close-up map, north up,
  with distance rings, your recent way and the spots around you. The globe zooms, by itself or with
  + and -. On the Trip page, the Dashboard and the globe overlay (Overlays page: Map, Globe size).
  Multi-stop trips (Trip page): press "+ Trip" on saved spots, the app puts them in a short order and
  moves your waypoint on when you arrive (at your next /showlocation). Say "start trip", "next stop",
  "previous stop" or "end trip". It can go round and round, for mining.
  Saved spots: search, sort by distance, add a note and one of your own screenshots.
  Trip history: places, quantum jumps and positions of past sessions, also on the map.
  Share a spot: a link, a code or a QR picture you send yourself. The link opens your friend's own
  running VerseLink (0.4.109 or newer) on their PC, which asks before saving. It holds only the
  position, its time, the type, and the name and planet you type.

New in 0.4.108
  Turret view: sit down in a turret and the ship picture keeps your ship's type, but shows its
  turrets instead of the pilot's weapons. Yours is marked in gold with its real number of guns. It
  goes back by itself when you leave the seat. If the game doesn't say which ship the turret is on,
  the last ship you were in is drawn, or pick it from the list on the Ship panel.
  The G-force alert stays quiet for gunners.

New in 0.4.107
  Choose when each alert speaks: Copilot > Spoken alerts > "When" beside an alert. You can set the
  values (hull, shields, fuel, health, oxygen, G-force, payments ...), how long something must last
  and how often it is repeated.
  Objectives are summed up: "3 objectives completed in 12 minutes." instead of one line for each.
  Server lag is spoken only when it has lasted 5 minutes, and at most every 15 minutes.

New in 0.4.106
  G-force alert: quiet in normal hard turns. It speaks only when 9 G or more is held for 3 seconds,
  and at most once in 2 minutes. Change both numbers under Copilot > Spoken alerts. The game doesn't
  report a blackout, so this is an estimate; your suit makes a difference too.

New in 0.4.105
  Say commands in your own words: "enable my lights", "open my doors", "could you open the doors
  please". This works without the AI. "Don't open the doors" presses nothing.
  With the local AI and "Talk to it" on, freer sentences work too: "it's too dark out there" gives
  "Did you mean lights on?". Say yes (or click it) and it is sent. The AI itself never presses
  anything. The app remembers what you picked for those words (my-voice.json on this PC).
  Not sure what you meant: it presses nothing and lists up to three commands with what each one does.
  Say the number or click it.

New in 0.4.104
  Voice commands: short words like "ping", "fuel" and "lights" are understood far more often, and
  most commands are recognised much quicker. "Send a ping" works too. One press is still one action:
  "ping ping ping" pings once.
  Voice log (Copilot page): shows what you said, which command that was and what the game answered.
  Untick "Show what I said" to leave your words out.
  Teach it your voice (Copilot page): read the commands out loud; when the recogniser writes one
  differently in your voice, the app remembers that on this PC (my-voice.json). Nothing is pressed
  while you teach, and a word that sounds like another command is refused.

New in 0.4.103
  Built-in local AI, optional: Copilot page > Local AI. Pick Qwen3.5 0.8B (about 560 MB, light) or
  Gemma 4 E2B (2.6 GB, better answers) and press Download; you can have both. It runs on this PC and
  answers questions about your ship and yourself, and writes the session recaps. Ollama still works.
  Live readout: tokens per second, video memory, memory, graphics card and processor it uses, also
  in the Dashboard's Copilot panel while the AI is loaded.
  "Works on": Processor leaves the graphics card to the game. Graphics card is quicker, but takes
  video memory from the game. The AI unloads after 5 minutes without a question.
  Talk to it: press push-to-talk and ask, for example "how are my shields?". It needs the built-in
  recogniser. Commands work as before. A question never presses anything, nor does an answer.
  Small models make mistakes: check the panels before you trust an answer.
  If the AI doesn't start, install Microsoft's Visual C++ Redistributable (x64):
  https://aka.ms/vs/17/release/vc_redist.x64.exe

New in 0.4.102
  Black box: when you die, go down, crash, lose your ship or take heavy damage, the last minute is
  saved and offered right away as a replay you can watch like a video. All of them are in the
  Gallery; the newest 40 are kept, tick "Keep" to hold on to one. "Show an example" plays a made-up one.
  The cause it names is a guess: the game never says who or what did it.
  Your own video beside it: in Gallery > Black box settings pick NVIDIA Instant Replay, AMD Instant
  Replay or Xbox Game Bar. Switch that recorder's replay on before you play and press its key
  yourself right after something happens. The app finds the file and plays it in step with the replay.
  It never records video. If a video doesn't play (HEVC or AV1),
  press "Open in your player".
  Dashboard: Pre-flight check, G-force and Earnings are new panels under More. The ship panel shows
  the G-force, and before takeoff what isn't right yet.
  Stats: Earnings (aUEC per hour by ship and contract) and a Ship logbook (hours, jumps, deaths).
  Copilot: new alerts for the pre-flight check, G-force, helmet, air, and lag that isn't your PC's
  fault (needs displayinfo 1, see below). Being hit is said once, after a calm; when your health stops
  dropping it tells you to heal. "Edit what the copilot says" lets you change or silence every line.

New name (0.4.87)
  SC Telemetry Dashboard became VerseDeck (and is VerseLink since 0.4.111). Your settings, passphrase, layouts and recaps are kept.
  Windows sees a new program, so it may ask again about the firewall if you use Tablet access or
  host squad sessions: tick Private networks and press Allow.

Connect to the game
  1. In Star Citizen: Options > Comms, FOIP, VR & Head Tracking. Set Game Telemetry to Yes
     (and Game Telemetry Actions to Yes for the control buttons), then click
     Game Telemetry Passphrase to copy it.
  2. Paste the passphrase into the app when asked. It is never logged. Tick "Remember on this PC"
     to save it encrypted with your Windows account so the app connects by itself next time
     (forget it on the About page; if you regenerate it in game, paste the new one).
  3. For FPS / server FPS / ping on the Overlays and Recap pages, type in the game console:
     server.game.telemetry.debug.displayinfo 1

Saved locations and planet view (Trip page, 0.4.53)
  The game gives no position by itself. In game chat type /showlocation and press Enter: the game
  copies your position. Then press "Save location" or "Update position" on the Trip page, or press
  push-to-talk and say "save location", "save cave", "save mining spot", "save wreck",
  "save base", "save secret", "save favourite", "save enemy", "save station", "save asteroid area",
  "location update", "next waypoint" or "previous waypoint". The app never types into the game.
  - Automatic (0.4.55, tick it on the Trip page): after you type /showlocation the app takes the
    position by itself, the copilot asks "What is this spot?" (or says the way to your waypoint)
    and a small card offers the spot types and Skip. Answer by voice
    ("save cave", "save mining spot"...) or click. While it's on, the app looks at the clipboard
    about once a second and uses only the game's "Coordinates: x y z" line; anything else you copy
    is ignored and never kept or sent. Off: the clipboard is read only when you press or say.
  - Pick a type (location, base, cave, ore, wreck, secret, favourite, enemy, other), set one as your waypoint, and
    after two updates the app shows distance, how many degrees off course you are, closing speed and
    time to go. It can't say left or right: the game doesn't say which way you face.
  - The "waypoint" is the app's own target. The game has no way for apps to place an in-game marker.
  - Planet view: our own plain globe with a grid, your spots, your last fix and a line to the
    waypoint. No terrain or outposts (the game's maps are CIG's artwork). Spots go on the globe when
    /showlocation gives a position measured from the planet's centre; star-system positions taken
    near a planet drift as it turns and stay in the list only.
  - Calibrate a planet or moon once (0.4.56): the game gives star-system positions and planets
    turn, so land or stand still, press "Calibrate" in the Planet view (or say "calibrate planet")
    and type /showlocation three times about a minute apart. The app works out how that body
    turns from your own positions; then all your spots there (old ones too) go on the globe and
    distances to them don't drift. It assumes the body's centre sits at the system's z = 0, which
    only affects where spots sit north/south on the globe, not distances or the compass.
  - Compass (0.4.56): a heading tape with your waypoint on it, "12° RIGHT"/"LEFT", distance, speed
    and arrival time. It turns live with your ship's heading from telemetry; between fixes the
    app moves you on from your last /showlocation using the ship's heading and speed (only near
    the planet, not in quantum). On foot there's no heading in telemetry: then it shows distance
    and degrees off course from your last two fixes. On foot on a calibrated planet (0.4.63): it says
    which number to face: "FACE 275" means turn until 275 is in the middle of the compass strip
    at the top of your helmet, then walk (0.4.64: the app's strip looks like the helmet one, with
    275 boxed). After your next /showlocation it also says how far to turn left or right. If
    walking toward that number makes the distance grow, the game's numbers run the other way: the
    app learns that by itself from two /showlocation fixes taken while flying a ship.
    0.4.65: on foot it shows two numbers, "YOU WENT 220" (orange, the way you walked between
    your last two /showlocation) and "FACE 269" (green). If "You went" doesn't match what your
    helmet showed while walking, open "Helmet showed another number?" under the compass, type
    the helmet number and press Set: the app fixes its numbers to match the game (Reset undoes it).
    0.4.66: "Getting closer / farther" lists the distance at your last fixes. The helmet check
    keeps several walks: one walk can fit two ways the numbers might run, so if it says so,
    walk toward a quite different number (for example 0 or 180) and enter the helmet number again.
    0.4.67: the compass and globe overlays and the Dashboard "Planet & waypoint" panel show only
    on or near a planet or moon (on foot: the game's location names a planet or moon; in a ship:
    the game reports an altitude; never in quantum) and hide everywhere else. Add &always=1 to an
    overlay's address to keep it on. The Trip page always shows them.
    0.4.68: option "Globe only while flying to a waypoint" (Dashboard panel checkbox; Overlays
    page option for the globe, &when=waypoint): the globe shows only in a ship, on or near a
    planet, with a waypoint set. Calibration: a countdown pill on every page and in the compass
    and globe overlays shows when to type the next /showlocation (one minute apart), and the
    copilot says "Type slash show location now. Point 2 of 3".
    0.4.69: in a ship near a planet the compass shows Altitude, Above ground and Climb (rate of
    climb or descent), and the globe caption shows them too.
  - Phones (0.4.70): on a phone the Dashboard puts every panel in one column you scroll
    (also sideways), text stays at normal size, and the page tabs wrap under the logo.
  - Button and icon size (0.4.71): the "⤢" box under the logo picks Auto, Small, Normal or Large.
    Auto = Large on touch screens (phone, tablet: every button at least 44 px, bigger icons and
    tabs, text at least 100 %) and Normal with a mouse, so the PC looks as before. With Automatic on, every
    /showlocation updates it and the copilot says it (no "What is this spot?" while a waypoint is set). On the Trip page, the Dashboard's
    "Planet & waypoint" panel (opens by itself near a planet) and as overlays ("Waypoint
    compass", "Planet globe") on the Overlays page and over the game.
  - Saved in bookmarks.json in your data folder. Nothing is shared.

Trade (0.4.36, new page in 0.4.275)
  Three views, with our own picture for every commodity:
  - Sell my cargo: your hold, what it is worth, the best single stop, other places, and what you
    would get by selling each thing at its best place. The game doesn't report cargo, so you add
    it there or tell the copilot.
  - Find a run: what to buy, where to sell it and the profit, for the ship you sit in and the
    money in your wallet. "Start this run" keeps the trip at the top of the page.
  - Prices: every commodity, where to buy it cheapest and where to sell it best.
  Tell the copilot, by voice or typed: "I found 12 medical supplies and 8 gold", "I bought 46
  quartz", "where can I sell my cargo", "what is a good run", "I sold it".
  When your wallet changes at a shop it can ask whether you bought or sold something. Nothing is
  noted until you say yes, and you can turn the question off on the page.
  Prices come from UEX (uexcorp.space): reported by players, so they can be old or wrong. The app
  loads the whole price list and searches it on your PC. Nothing from the game (place, ship,
  money, cargo) is sent. Needs internet; the last list is kept for when there is none.

Mining (0.4.36)
  Signature lookup: type the number your scan shows to see which ore and how many rocks (values
  for patch 4.10, editable). Break calculator: an estimate from rock mass, resistance and your
  lasers. Where ores are: planets and moons per ore (from UEX). Refinery timers: add a job and the
  copilot tells you when it's ready (the app must be running). Blueprints: your own checklist.
  Your refinery jobs and blueprints are saved only on this PC.

Stats (0.4.34)
  The Stats page keeps lifetime numbers from every session, on this PC only: play time, aUEC
  earned, distance flown, quantum distance and jumps, deaths, contract kills, top speed. Charts
  per day (or per week for long ranges) with a pick of what to show, records such as best
  earning day and longest jump, where your time goes, ships flown most, and a table of every
  day. The game doesn't report ships destroyed or anything about your target, so "Contract
  kills" counts targets in objectives like "Eliminate 3/5 hostiles". Stats from sessions before
  0.4.34 start from the recaps still saved (the last 50). "Reset lifetime stats" clears them.

Top menu fold on scroll (0.4.54)
  Under the logo: ▴ hides the menu, ⧉ keeps the window on top, and "Fold on scroll" (off by default)
  lets the menu scroll away on long pages while a thin strip with the page icons stays at the top.
  Click the strip to jump back up to the full menu.

Dashboard menu (0.4.33)
  The Dashboard's toolbar (profiles, Arrange, undo, display settings, minimised panels) is folded
  into the "☰ Menu" button at the top, so panels get the room. Press it to open, again to close.

Tablet access (0.4.33, off by default)
  Use a tablet or phone on your home Wi-Fi as a touch panel. Open the Tablet page, tick
  "Let paired devices on my home network open the dashboard", then scan the QR code with the
  tablet (or open the address shown and type the 6-digit code). Only devices on your own network
  can connect, each one must be paired once, and nothing goes to the internet. A tablet sees the
  Dashboard, Trip, Engineering and Vitals pages; each tap on a control presses that one control.
  Windows may ask to allow the app through the firewall: tick Private networks. Remove a device
  on the Tablet page at any time.

A theme for on foot (0.4.98)
  When you leave your seat, the app and the overlays that follow it change to the theme picked in
  Settings > Look > On foot. It starts as the Star Citizen style; any other theme works too.
  Back in a seat, your own theme or the look linked to that ship returns. Pressing On foot or Flight
  on the Dashboard changes the look too. To keep one look everywhere, pick "No change on foot".

The globe in quantum (0.4.97)
  The globe stays during a quantum jump to a place on a planet or moon, and hides for stations and
  deep space. The game gives only the destination's name, so the app goes by your saved spots, the
  planets and moons themselves, and places where an earlier jump ended low over a planet. The first
  jump to a place it doesn't know yet hides the globe; after that it stays.
  When you arrive at a planet or moon, the compass and globe ask you to type /showlocation, until
  you do: the game doesn't give your position after a jump.

Your ship on the globe (0.4.96)
  In a ship you are a triangle that points where your nose points (on foot a dot: the game doesn't
  say which way you face). Flying to a waypoint, the overlay globe turns so the arc of the way shows
  from the side; without a waypoint you stay in the middle.
  In a quantum jump to a saved spot on the same planet or moon, the globe turns to show the whole
  jump and the triangle moves along the arc by how much of the distance is done. The game doesn't
  give your position, so this is an estimate. After the jump, type /showlocation to put it right.
  The app knows the spot when its name, or the place it was saved at, is the jump's destination.

Fitting more panels on the Dashboard (0.4.100)
  Next to Flight / On foot, "Layout" lines all open panels up in an even grid: automatic, or 2, 3
  or 4 columns. Panels that open or close later join the grid by themselves. To make one bigger,
  use its arrows or drag its edge: the others keep their places and the layout becomes "My own".
  Pick "My own" to go back to your own places. Flight and On foot each keep their own choice.
  Drag a panel onto the left or right side of another to put them side by side, onto its top or
  bottom to put it above or below, or onto its middle to swap. The narrower arrow on a panel that
  fills the whole row brings the next panel up beside it.

Resizing Dashboard panels (0.4.95)
  Panels next to each other share a border. Drag any edge of a panel, or its corner: it gets wider,
  narrower, taller or shorter, and the panel beside, above or below it gives or takes exactly that
  much. The rest of the board stays where it is. Ctrl+Z undoes it. With "Moving panels: Freeform" in
  Settings, making a panel smaller leaves the space empty instead.

The globe follows you, and more spot types (0.4.94)
  The planet globe overlay turns as you fly, so you stay in the middle. Between /showlocation your
  position is an estimate from the ship's heading and speed; each new /showlocation puts it right.
  Spots on the far side show small at the edge, in the direction you'd go to reach them.
  New spot types: Base, Secret, Favourite and Enemy. Every type has its own icon and colour on the
  globe, in the list and in the "What is this spot?" card. Change a saved spot's type in the list.

Settings, and your ship on the Dashboard (0.4.93)
  Settings have their own section: the Settings button on the Dashboard, or the Settings tab on any
  page. They open beside the Dashboard, so you see each change at once.
  The Dashboard's Ship panel now shows the same ship drawings as Engineering, from above, with the
  side view under it while you're landed.
  The glow of the vitals gauges no longer gets cut off at the edges, in all four styles.
  The ship triangle now sits on the line in the quantum travel overlay and pop-up.

Vitals styles (0.4.92)
  Settings > Vitals style: Life-support canisters, Organ holograms, Under
  the microscope, or Neon rings (light, for low-end PCs). Next to it, "Still" keeps the same pictures
  without movement: only the level goes down with the number. Settings shows what the picked style
  costs on your PC. Without 3D graphics the app uses Neon rings by itself.

Match my ship (0.4.92)
  Engineering > Match my ship: link a theme or your own colour to the ship you're in, to another ship,
  or to every ship of a maker. The app, and overlays that follow it, wear it while you're in that ship.
  The game doesn't tell the app what colour a cockpit is, so you pick it.

Ship control buttons (0.4.91)
  Buttons keep their size and place when they show an answer such as "Unavailable" after a press.

Flight and On foot (0.4.90)
  With Auto ticked the Dashboard follows the game. Pressing Flight or On foot shows that layout only
  until you next sit in or leave a seat. To keep one layout, untick Auto first.

Bright background pictures (0.4.89)
  A bright Dashboard background is darkened by itself until the text is easy to read, and the Holo
  Glass panels get darker over it. To set it yourself, move "Background dim" (Settings, or the Gallery page); tick Auto to go back.

Overlay themes (0.4.88)
  Overlays over the game and in OBS use the app's theme (Settings).
  To give them another one, pick it under "Overlay theme" on the Overlays page. Each overlay can
  also have its own theme; for OBS that is part of its address (&theme=amber), so copy it again.

Overlays over the game (0.4.33, one monitor)
  On the Overlays page tick "Show over the game" on any overlay. It appears in its own
  see-through window above Star Citizen; clicks go through it to the game. To move them, press
  Ctrl+Shift+O in game (change it on the Overlays page: "Move hotkey"), or use "Move and resize"
  on the Overlays page or the tray menu. No Alt+Tab is needed.
  Since 0.4.203 this opens one arranging screen over the game. It shows every overlay at its real
  size with an example in it. Drag to move (they snap to the screen's edges and middle and to each
  other; hold Alt for no snapping). Drag the corner or turn the mouse wheel to change the size. The
  list picks one that lies under another, "Take off" removes it, and Undo takes a change back.
  Keys: arrows move (Ctrl: one pixel), Shift + arrows change the size, Tab picks the next, Enter or
  the hotkey goes back to the game. Your ship gets no mouse or keyboard meanwhile, so stop first.
  Streak and mapping alerts (since 0.4.184): big words for low flying streaks, new titles and
  mapped sections, and a card with your totals when a streak of 3 or more ends. It replaces the
  box of mapper numbers; those are on the Exploration page under Mapper.
  Set the game to Borderless window mode: nothing can show over exclusive Fullscreen. The
  overlays are this app's own windows; nothing is added to or changed in the game.

Dashboard
  The app opens on the Dashboard: trip, ship, systems, vitals, location, contract, session,
  performance, copilot and squad on one page. Drag a panel by its title to put it anywhere
  (it snaps to a fine grid; panels it lands on move down) and by its bottom-right corner to
  resize it, or by any edge (double-click the corner to fit the content). The title bar buttons change the
  width, collapse or hide it, and "Details" opens the full page. The ⛶ button shows the panel's
  whole detail page right inside it (press again to go back); "Show all details" does that for
  every panel and "Compact all" puts everything back. With "Text follows panel size" ticked,
  text in a panel grows when you make the panel bigger. "Text size" makes text and
  panels bigger or smaller on every page; Auto fits the window. "Page width" uses the whole
  width of a wide or ultrawide monitor (Auto does that on screens 2200 px wide or more); panels
  keep their places and stretch with it.
  "Animations" follows the Windows setting or can be set On or Off; the heartbeat always moves
  unless Animations is Off.
  "Height: Fit to window" (the default) makes the whole Dashboard fill the window with no
  page scrolling: panels grow or shrink together, but never below the height where their
  main values stay readable, and text never gets smaller than 85%. If the window is too
  small for everything, the least important panels (last in your Arrange order) are put
  away for now and named in a note; make the window bigger or let the page scroll to see
  them. "Free (page scrolls)" is the old behaviour. "Settings" opens animations,
  text size, page width and height.
  Flight / on-foot mode (chip at the top, choices in Settings): on foot, the Ship,
  Controls, Systems and Trip panels minimise; in a ship, Ship, Controls, Systems, Trip and
  Vitals stay open and the other panels (Location, Contract, Session, Performance, Squad,
  Copilot) minimise. Vitals is shown in both. "Which panels minimise" lets you choose per mode;
  ▾ on a minimised panel opens it until the mode changes. It only changes what's shown.
  Weapons panel (Dashboard and Engineering): your current ship's weapons, each with a small
  picture of its type (cannon, repeater, gatling, scattergun, mass driver, missiles) coloured by
  damage (laser blue, neutron green, distortion purple, ballistic amber, missiles red), ready or
  off, the active weapon group and your decoys and noise. The game only reports each weapon's
  name, so the type and damage are guessed from it. The ship schematic draws one mount per
  weapon the game reports, in the same colours (grey when off). The game doesn't say where each
  weapon sits, so guns sit right on the hull edge at fixed hardpoints in mirrored pairs (up to 10
  plus one under the nose before they double up); missiles sit under the hull. Hover a hardpoint
  for details: type, power, ready to fire, active group, ship weapons power, weapons system
  state, gimbals and staggered fire. The Weapons list counts missiles and torpedoes the game lists.
  EMP, quantum dampener (QED) and interdiction: the game decides which actions apps may press,
  and the SDK doesn't list them in advance. If your game offers any of these, they show up by
  themselves under "Combat systems (offered by the game)" in Controls, with their own icons.
  Each press sends one tap; holding a button down (e.g. to charge) isn't done by the app.
  Voice bar (Dashboard Copilot panel and Copilot page): a live line shows what push-to-talk is
  doing (listening, then the phrase it heard). When it isn't sure it shows big numbered tiles
  (1, 2, 3) for 30 seconds: press push-to-talk and say the number, or click a tile. "Phrases you
  can say" lists every phrase with a search box; clicking one puts it in the box (press Send).
  Quantum travel pop-up (Dashboard, on by default; Settings): while in quantum the
  Dashboard shows a full-window warp view with destination, ETA and distance; on arrival it says
  "Arrived at …" and goes back to the Dashboard. Click or Esc closes it for that jump.
  Pop-up style (Settings → Quantum pop-up): Warp (star streaks), Plain trip (a route
  line with your ship moving along it, no stars) or Off.
  Pop-up see-through (Settings): how much of the Dashboard shows through the pop-up,
  from solid to mostly see-through (default 30%).
  Quantum fuel range: the game reports only the fuel level, so the app learns how far each ship
  goes on a tank from your own jumps (kept on this PC) and then shows "≈ 480 Gm · ≈ 15 jumps"
  in the Trip panel and the pop-up. It shows after the first jump with each ship.
  Refuel or service beacon: apps can only press actions the game offers. If it offers a beacon,
  refuel or distress action, it appears under "Service and refuel (offered by the game)" in Controls.
  Contract panel: giver, time left, objectives, and for kill objectives ("Eliminate 3/5") one mark
  per enemy, crossed out when down. The game sends no reward, blueprint or enemy list, so those
  can't be shown. Copilot cheers (Copilot page, on by default): "Another one bites the dust! 4 of
  5" when a kill objective counts up, "Objective complete", and "Payment received: plus N aUEC".
  Overlay layouts (Overlays page): Session stats, Performance and Ship can be shown as a Grid,
  One line or a Column. The choice goes into the overlay's address (&layout=line), and the
  suggested OBS width × height updates to match. It's the overlay's layout, not a resolution.
  Quantum trip overlay (Overlays page): destination, progress bar, ETA and distance left.
  It is invisible unless you are in quantum travel, shows "Arrived at ..." for 4 seconds,
  then hides again. Card 520 × 170 or One line 900 × 64.
  Top menu: the connection status is a small pill above the logo; under the logo are the version
  and two small buttons: ▴ hides the logo and page tabs, leaving a thin strip ("▾ Menu" on it
  shows them again, remembered), ⧉ keeps the window on top, and Spectrum ↗ opens RSI Spectrum
  in your browser (these stay on the strip too). Every page tab has an icon; on the thin strip
  the icons alone switch pages (hover one for its name).
  The connection status is a fixed-size pill, so "Reconnecting" never moves the tabs.
  Text size Auto now shrinks down to 65 % in small windows so everything still fits.
  Animated copilot overlay (Overlays page): the copilot flies in when it speaks, then leaves
  ("Always show the copilot" keeps it). "Look: 3D hologram head" swaps the drone icon for a
  realistic glowing point-cloud head with voice bars either side; its jaw opens while it talks
  (&style=head, &headsize=170 sets its height in pixels). While the desktop app is speaking
  aloud, the overlay waits for the sound: each sentence's words, mouth and bars start when that
  sentence starts playing, and the mouth follows the real loudness of the neural voice. The mouth follows the
  words being said, timed from the text, not the sound itself. Alerts turn it amber.
  Always on top: "📌 Pin on top" at the top of every page (desktop app) or "Always on top" in the
  tray menu keeps the window above the game and other windows. It is remembered.
  Turrets: when you sit in a turret (gunner seat or turret mode), or a weapon's name says
  "turret", the schematic shows a turret dome with one barrel per gun, and the Weapons list
  shows a small turret diagram with each of its guns (up to 4) drawn in its own colour.
  Spectrum ↗ (top bar) opens RSI Spectrum in your normal browser: you sign in on RSI's own site,
  never inside this app.
  Minimised panels (by the mode or by ▾) move to a "Minimised" strip above the panels; click
  one to open it. The open panels move up and widen into the freed space. Your saved layout
  is not changed, so everything goes back when the panels open again.
  "Arrange…" lays the Dashboard out for you: start from a preset (Combat, Hauling and trading,
  Exploration, Mining and salvage, Squad play, Streaming and performance, Everything), put the
  panels in order of importance with ▲ ▼ and pick Large, Medium, Small or Hidden for each.
  Important panels go bigger and nearer the top left. Your order is saved with the profile.
  Ctrl+Z (or "Undo") takes back the last move, resize or other layout change, up to 50 steps;
  Ctrl+Y or Ctrl+Shift+Z (or "Redo") puts it back. ◂ and ▸ on a panel make it narrower or
  wider; panels can be made as small as 1/8 of the width.
  Layouts save by themselves to the chosen profile; "Save as new profile" makes another
  (for example Combat, Hauling, Mining) to switch between.

Engineering page
  The ship schematic with the control buttons right below it; on the right, compact
  "Needs attention" lines, small system status chips, weapons and what you're doing.
  "Your ship" shows a flat drawing of the ship you're in from above, the side and below; press a
  view to make it the big one. It moves with the game: landing gear, doors, landed or in flight,
  engines, shield faces, overall hull health and weapon states. "Systems schematic" is the older
  drawing with a label for each system.
  Weapons: the drawing shows exactly the guns and racks the game lists for your seat, on the area
  of the ship where the real ship has them (nose, wings, top turret and so on). Weapons from the
  ship's standard fit that the game doesn't list for your seat are dimmed; dashed ones are on the
  other side of the ship. Pick any ship from the list to see its standard fit.
  There is one design per group (snub, light, medium and heavy fighter, gunship, bomber, salvage,
  mining, hauler, sub-capital, capital and so on). The designs are our own, not the real ships'
  shapes. The game reports overall hull health and one state for all doors, not damage per part.

Controls (Engineering page and the Dashboard's Controls panel)
  Every button has an icon and shows the game's current state. Press "Customise" (or ✎ on the
  panel) to drag buttons anywhere, rename or add groups, remove buttons, or add any action the
  game offers. Your arrangement is saved with the Dashboard profile. Each button still sends
  exactly one action per press; nothing is ever pressed automatically.

Quantum trip
  A jump shows even when the game doesn't name the target ("Quantum target"), and the line
  "Game reports" under the trip shows what the game sends about the quantum drive.

Gallery and background
  The Gallery shows the screenshots you take in the game (it finds the StarCitizen\LIVE\
  ScreenShots folder, or paste its path). Click one to crop, turn, flip, adjust colours, add a
  vignette, HUD frame or text, then Save copy (originals are never changed), Download, or
  Use as Dashboard background (with dim and blur sliders in the Gallery).

Tray icon
  The app shows an icon by the clock (look under the ^ arrow if Windows hides it). Hover it or
  right-click it for status: game connection, ship, location, session time and deaths.
  Closing the window keeps the app running in the tray, so alerts and voice keep working.
  To end the app, right-click the tray icon and choose Quit.
  Starting VerseLink while it is already running asks whether to show that one or to close it and start again.

Updates
  About page > Version and updates shows the version you run. Paste the link of the
  GitHub page where new versions are posted and press Save (a latest.json address works too). The app checks it at start and every
  6 hours, shows "Update available" in the header and the tray, and installs only when you press
  Update now: it downloads the zip, checks its sha256, replaces the files here and restarts.
  Or download the new zip yourself, leave it in your Downloads folder, and press
  Look for zips under "Update from a downloaded zip" (you can pick another folder there).
  Keep the app in a folder you can write to (for example Documents, not Program Files).

Demo without the game
  Make a shortcut to "VerseLink.exe" and add  --mock  after the path,
  or run in a terminal:   scdash.exe --mock   and open http://127.0.0.1:8642/trip/

Voice
  When it isn't sure what you said, the copilot asks "Did you mean one, gear down, or two,
  gear up?". Press push-to-talk again and say the number (or "cancel"), or click the option
  on the Copilot page. Nothing is sent to the game until you pick; options expire after 30 s.
  The Voice log on the Copilot page shows what every press heard and the closest phrases.
  Shield levels are only spoken when you ask ("shield status"), unless you tick "Shields" in
  the Copilot alerts. Even then nothing is said in NAV mode or with shields powered off.
  Push-to-talk is F9 (change it on the Copilot page; mouse side buttons work too: Mouse4,
  Mouse5): press it once, wait for the short tone and the "Listening" badge, say one phrase.
  The app watches the key itself, so it works with the game in front and the game still
  gets the key too (unbind F9 in the game if it does something there). If nothing happens,
  open the Copilot page: "Push-to-talk check" shows whether the key was seen, which
  microphone was used and what went wrong; "Listen now" tries the microphone without the key.
  Built-in recogniser: on the Copilot page pick a recogniser and press Download once (108 MB from
  GitHub). It runs on your PC and only checks which phrase from the list you said; if no phrase
  clearly fits, nothing happens. "Test my mic" tries it without pressing anything in the game.
  Until it's downloaded, or if you pick "Windows speech", the Windows speech recognizer is used.
  Better copilot voice: on the Copilot page press "Download voice" once (115 MB from GitHub).
  It's the Kokoro neural voice, made on your PC (US and UK, male and female voices, speed
  setting). Until then, or if you pick "Windows voices", the Windows voices speak.

Boost (Boost tab)
  Power plan: "Use High performance" while you play, "Restore" puts your plan back; or tick
  the box to switch automatically while the game is connected. Heavy background apps: your
  own apps using lots of memory or CPU, closed only when you press Close. Links to Windows
  Game Mode and GPU scheduling settings. "Clear shader cache" empties %LOCALAPPDATA%\Star Citizen
  (caches only) while the game is closed. Boost never touches the game, its anti-cheat or
  Windows' own processes, and doesn't "clean" RAM.
  Your PC: reads your graphics card, video memory, processor, memory, screen and the game's
  drive, and lists game settings that suit them. You set them in the game yourself: RSI's rules
  don't allow tools to change game files. What's holding FPS back: shows live whether it's the
  graphics card, video memory, processor or an FPS limit (needs debug info on in the game:
  server.game.telemetry.debug.displayinfo 1). Before and after test: measures one minute, so
  you can see whether a setting helped. Results stay on this PC.

Other files
  VerseDeck.exe, SC Telemetry Dashboard.exe   the app's old names: they only open VerseLink.exe, so
                      old shortcuts and updates from older versions keep working
  scdash.exe          the same dashboard without a window (opens in your browser)
  WebView2Loader.dll  needed by the app window; WebView2 is built into Windows 10/11
  onnxruntime*.dll    ONNX Runtime by Microsoft (MIT), runs the neural voice; telemetry off
  THIRD-PARTY.txt     credits and licences for the voice parts
  OFL-*.txt           licences for the bundled fonts
  version.txt         the version of this package (used by "Update from a downloaded zip")
  LicenseRef-StarCitizen-Developer-Terms.txt   the SDK licence this app is built under

Support and privacy contact
  For help, bug reports or questions about your data, contact TCF on Discord:
  https://discord.gg/vxsgeQX8D
  Never post your Game Telemetry passphrase there. Nobody needs it to help you.

Your data (settings, recaps, the downloaded voice) is in %APPDATA%\sc-telemetry-dashboard. Delete this folder and
that one to remove the app completely.

Free, non-commercial fan tool. Not made or endorsed by Cloud Imperium Games.
