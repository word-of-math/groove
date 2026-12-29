# Groove

Smart lights that play patterns you write by hand.

![The app, with Campfire playing in a bedroom](docs/app.png)

Groove runs on a small server at home. It talks to your lights over Bluetooth and Wi-Fi, and you
use it from a web app or from the command line. Nothing goes through a cloud.

It works with:

- ELK lights over Bluetooth, the ones that use Lotus Lantern, Magic Lantern or duoCo Strip
- LIFX and WLED over Wi-Fi
- anything Home Assistant already controls, such as Hue

It's new, and so far it has only been tested with simulated lights.

## Get it running

You need Docker. For Bluetooth lights, the server also needs a Bluetooth adapter and BlueZ:

```sh
sudo apt install bluez
```

Then:

```sh
git clone https://github.com/word-of-math/groove
cd groove
docker compose up -d --build
```

The first time takes a few minutes. After that, open `http://your-server:1970`. On an iPhone, tap
Share, then Add to Home Screen, and it opens like any other app.

![Writing a groove, arranging a room and the schedule, on a phone](docs/phone.png)

Your time zone, another port and the link to Home Assistant go in a file called `.env`. Copy
`.env.example` to get started.

To update, run `git pull`, then `docker compose up -d --build`. Your files in `data/` stay as they
are.

## Add your lights

1. Close Lotus Lantern, Magic Lantern and the like on your phone. These lights only talk to one
   thing at a time.
2. Open **Lights** and tap **Add** next to one. It blinks once it's connected.
3. Give it a name and say which piece of furniture it is.

To give a light back to its own app, remove it here, or stop Groove for a while.

## Write a groove

A groove is a small text file. There are three moves, each with its own mark:

```
groove Campfire
tempo 80

ember = orange 45%                  # = names a color
flame = gold 90%
coal  = red 20%

fire | ember flame? coal flame |    # | writes a pattern, one mark per beat
glow | coal  ~      ember ~    |

fire --> headboard                  # --> connects it to lights
glow --> left & right
```

| In a pattern | |
| --- | --- |
| `ember` | light up in that color |
| `.` | go dark |
| `-` | hold |
| `~` | fade to the next color. Several in a row make a longer fade |
| `flame?` | maybe, about half the time |
| `any` | one of the groove's colors |
| `(red blue)` | share one beat |

| Arrows mean "then it goes to" | |
| --- | --- |
| `a --> left & right` | both at once |
| `a --> left --> headboard --> right` | travels, one beat between stops |
| `a --> left -- 2 beats --> right` | travels, two beats between stops |
| `a x4 --> b --> everything` | `a` four times, then `b`, on every light |

Colors are names like `hot pink`, codes like `#ff8800`, or a warmth like `2700K`. Add a percent to
say how bright. `once over 20 min` plays something one time, slowly, like a sunrise. `theme Miami`
swaps the colors for a theme's.

Grooves play in any room. Words a room doesn't know take turns on its lights.

## The command line

![What's on, in a terminal](docs/status.png)

```sh
alias groove='docker exec -it -e COLORTERM groove groove'

groove                          # what's on
groove play tide --in bedroom   # watch it play. q leaves, and it keeps playing
groove color left teal --fade 5s
groove off bedroom --for 20m    # then it goes back to how it was
groove new rain                 # pick a template and write it
groove help
```

`groove play` shows the groove while it plays:

![groove play campfire, live in a terminal](docs/player.png)

It's one program with nothing else to install, so it can also live on your own Linux computer. Take
it out of the container, copy it over, and tell it where the server is:

```sh
docker cp groove:/usr/local/bin/groove .
export GROOVE_URL=http://your-server:1970
```

Then `groove edit rain` opens your own editor, and every time you save, the lights follow. With Rust
installed, `cargo install --path .` should do the same on a Mac, though nobody has tried that yet.

## Your files

Everything lives in `data/`, as text. Change a file by hand and it's picked up within a second.

```
data/home.profile          which lights there are, groups, and what happens when
data/grooves/              campfire.groove, tide.groove ...
data/themes/               miami.theme ...
data/rooms/                bedroom.room ...
data/templates/            what "groove new" starts from
data/guest.profile         switches to use together, with --as guest
```

The schedule is part of `home.profile`. A `# ` in front switches a line off:

```
sunset        --> Campfire --> bedroom
6:45 weekdays --> Sunrise  --> bedroom
# 11 pm       --> off
10 pm         --> warm white 30% --> bedroom -- 1 hour --> off
```

## Home Assistant

Both directions are optional. Set what you want in `.env`, then run `docker compose up -d` again.

- **Your lights in Home Assistant:** set `MQTT_HOST`. Every light shows up by itself, and every room
  shows up as a light with your grooves as its effects.
- **Its lights in Groove:** set `HA_URL` and `HA_TOKEN`. They show up under **Lights**.

## If something's off

| | |
| --- | --- |
| The app says there's no Bluetooth adapter | Many servers don't have one. A small USB adapter works. `bluetoothctl show` on the server should list it. |
| A light doesn't show up | Close its phone app, and check that it's plugged in and near the server. |
| A light says it's out of reach | It keeps trying, once a minute at most. The distance to the server is what counts, not to you. |
| LIFX or WLED don't show up | They have to be on the same network as the server. A LIFX light on another one can be added by hand in `home.profile`: `Lamp = LIFX 192.168.4.20` |
| Port 1970 is taken | Set `GROOVE_PORT` in `.env`. |

Anyone on your network can use Groove, like most things at home. If you put it behind a proxy, add
a login there.

## For scripts

```sh
curl -X POST http://your-server:1970/api/ask -H 'content-type: application/json' \
  -d '{ "in": "bedroom", "play": "campfire", "bright": 60, "fade": "5s" }'
```

| `/api/ask` takes | |
| --- | --- |
| `in` | a light, a room, a group, or nothing for everything |
| `on`, `color`, `bright` | `true`, `"teal 40%"`, `40` or `"+10"` |
| `play`, `playing`, `stop`, `theme` | a groove, `false` to pause, `true` to end it, a theme |
| `fade`, `for`, `blink` | `"5s"`, `"20m"`, `true` |

`GET /api/home` has everything there is to know, and `GET /api/events` sends it again whenever it
changes.

## Working on it

```sh
cargo run -- serve                                        # files go to ~/.groove
GROOVE_WEB=web GROOVE_PRETEND=1 cargo run -- serve        # web app from disk, and lights to play with
cargo test                                                # needs dbus-daemon, and mosquitto for one of them
cd web && npm test
```

The server and the web app each read grooves by themselves, so what you see is what the lights do.
After changing one reader, run `node web/test/expected.mjs` and `cargo test` to see if they still
agree.

## Thanks

The Bluetooth messages were worked out by [elkbledom](https://github.com/dave-code-ruiz/elkbledom)
and [uantii-hex-ble](https://github.com/rnodern/uantii-hex-ble). The web app uses
[Preact](https://preactjs.com) and [htm](https://github.com/developit/htm), and the fonts
[Onest](https://github.com/googlefonts/onest) and
[JetBrains Mono](https://www.jetbrains.com/lp/mono/). The licenses of the parts included here are in
[licenses](licenses).
