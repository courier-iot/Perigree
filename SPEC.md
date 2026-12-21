# Perigee language reference, v0.10.0

Perigee is a statically typed language. A program is a set of bodies (objects with private
data) that communicate by signals (messages). This file describes the whole language.
Source files end in `.peri`.

## A program

The top level can contain `dock`, `shape`, `fn` and `body`, plus exactly one `mission`, in
any order. The program starts at the mission. Write one statement per line, without semicolons.
Comments start with `//` and sit on their own line or at the end of a line.

Names of shapes and bodies start with a capital letter. All other names must not.

## Types

| Type | Holds | Example |
|---|---|---|
| `whole` | 64-bit whole number | `42`, `1_000_000` |
| `real` | 64-bit decimal number | `3.5`, `4.0` |
| `text` | text | `"hull at {hull}"` |
| `truth` | true or false | `true` |
| `list of T` | items of one type | `[1, 2]`, `[] of whole` |
| a shape's name | a group of named values | `Planet { name = "Mars" }` |
| a body's name | a launched body | `launch Probe` |

Types are fixed and checked before running. A variable's type
comes from its first value. Parameters and shape fields must state their type. There are no
automatic conversions.

Lists and shapes are copied when stored or sent, so changing one never affects another.
Bodies are not copied.

`{ }` inside text inserts a value. Quotes can't appear inside the braces.
Escapes: `\n \t \r \" \\ \{ \}`.

## Statements

```
speed = 5                    // create a variable
set speed = speed + 1        // change one (also: set a[0] = 1, set p.name = "x")
add 7 to numbers             // put an item at the end of a list

if speed > 3 {
} else if speed == 3 {
} else {
}

while speed < 10 { }
orbit { }                    // free everything made inside at the end; see Orbits
for i in 1 to 10 { }         // counts 1 up to and including 10
for item in numbers { }
stop                         // leave the loop
skip                         // go to the next round
return                       // leave; 'return value' in functions
```

Creating a name that already exists is an error. So is setting one that doesn't.
A variable lasts until the end of its `{ }` block. Loop variables can't be changed.

## Operators, loosest first

`or` · `and` · `not` · `== != < <= > >=` · `+ -` · `* / mod` · `-x`

- Both sides must have the same type. `+` is only for numbers.
- Comparisons can't be chained: write `a < b and b < c`.
- `whole / whole` drops the remainder: `7 / 2` is `3` and `-7 / 2` is `-3`.
  `mod` takes the sign of the left side.
- Whole numbers that get too large, and dividing by zero, stop the program.
- `==` compares lists and shapes by their contents, and bodies by which one they are.

## Shapes and functions

```
shape Planet {
  name: text
  distance: real
}

fn farther(a: Planet, b: Planet) -> truth {
  return a.distance > b.distance
}
```

Making a shape needs every field. Leave out `->` when a function returns nothing.
Functions can use docks but can't `launch`, `link`, `send` or `emit`.

## Bodies and signals

```
body Probe {
  hull = 100                      // private field and its starting value
  emits found(report: text)       // a signal this body can send

  on scan(target: text) {         // runs when a 'scan' signal arrives
    set hull = hull - 5
    emit found("{target}: hull at {hull}")
  }
}

mission {
  probe = launch Probe { hull = 50 }   // the { } part is optional
  link probe.found -> screen.show      // or -> other.name, for 'on name'
  send probe.scan("Mars")
}
```

- Bodies share no data, and their fields can't be read from outside. `self` is the body
  whose code is running.
- `send` adds a signal to a queue and continues without waiting. The mission runs to the
  end first, then signals are delivered oldest first. Each `on` block finishes before the next starts.
- `emit` sends a signal to every linked receiver, in the order they were linked. A linked
  screen prints immediately; a linked body receives it through the queue. With no links,
  `emit` does nothing.
- The program ends when the queue is empty.

## Orbits

```
mission {
  log = launch Log
  for planet in 1 to 1000 {
    orbit {
      scout = launch Scout
      link scout.reading -> log.record
      send scout.scan(planet)
    }                                // scout runs and is freed here
  }
}
```

An orbit controls how long things stay in memory. Without one, launched bodies last until
the program ends. At an orbit's closing brace, in this order:

1. Signals waiting for bodies launched in the orbit are delivered, including new ones that
   arrive while this happens. Signals for bodies outside the orbit keep waiting.
2. Every variable and body made in the orbit is freed at once.

- This also happens when `return`, `stop` or `skip` leaves the orbit.
- Values stored in outside variables, sent or returned are kept, because they are copied.
- A body launched by another body's `on` block belongs to that body's orbit, unless the
  `on` block opens an orbit of its own.
- Links to a freed body are removed. Using `send` or `link` with a freed body stops the
  program.
- Functions can use orbits too.

## Docks

A dock gives access to a device feature. List the ones the program uses at the top level:
`dock screen, keyboard`.

| Dock | Actions |
|---|---|
| `screen` | `screen.show(x)` prints a line, `screen.write(x)` prints without ending it |
| `keyboard` | `keyboard.ask("Name? ")` gives `text` |
| `clock` | `clock.now()` gives milliseconds since 1970 as `whole` |
| `dice` | `dice.roll(low, high)` gives a random `whole` from low to high; not for secrets |
| `files` | see below |
| `canvas` | see The canvas |
| `sound`, `music`, `phone` | see Sound, music and the phone |

| Files action | What it does |
|---|---|
| `files.exists(path)` | gives `truth`: is there a file or folder here? |
| `files.read(path)` | gives everything in a text file as `text` |
| `files.save(path, text)` | makes a file, or replaces what is in it |
| `files.append(path, text)` | adds to the end of a file, making it if needed |
| `files.remove(path)` | deletes a file for good |
| `files.list(path)` | gives the names in a folder, sorted, as `list of text` |

Paths are `text`. Files hold UTF-8 text, and nothing is added or changed, so write `\n` where
a line should end. If an action fails, the program stops and says why. Only `files.exists`
never stops the program, so use it first when a file might be missing.

## The canvas

`dock canvas` gives a program a screen to draw on. For now it only works in Android apps, and
not together with `keyboard`. What `screen` shows is only seen if the program stops with a
problem.

Places and sizes are `real`, in points: 160 to an inch on every phone. The top left is 0, 0,
and down is larger. Later drawings cover earlier ones, and stay until something covers them.

| Canvas action | What it does |
|---|---|
| `canvas.width()`, `canvas.height()` | the size, as `real` |
| `canvas.color(red, green, blue)` | gives a color; each part is a `whole` from 0 to 255 |
| `canvas.see_through(color, amount)` | gives a color that covers partly, from 0.0 to 1.0 |
| `canvas.clear(color)` | fills everything |
| `canvas.box(x, y, width, height, color)` | a filled box from its top left corner |
| `canvas.round_box(x, y, width, height, corner, color)` | the same with round corners |
| `canvas.circle(x, y, radius, color)` | a filled circle around x, y |
| `canvas.ring(x, y, radius, thickness, color)` | a ring, thickness going inward |
| `canvas.line(x1, y1, x2, y2, thickness, color)` | a line with round ends |
| `canvas.glow(x, y, radius, color)` | soft light that fades to nothing at the radius |
| `canvas.write(text, x, y, size, color)` | one row of letters from its top left corner |
| `canvas.text_width(text, size)` | how wide those letters are, as `real` |

Pictures are PNG, JPEG or WebP files from the folder given to `--with` when building:

| Canvas action | What it does |
|---|---|
| `canvas.load(name)` | gives a picture, as a `whole`; loading it again costs nothing |
| `canvas.picture(picture, x, y, width, height)` | draws it, from its top left corner |
| `canvas.disc(picture, x, y, radius, degrees)` | draws a round piece from its middle, turned |

The canvas also sends signals, which are linked like a body's:

| Signal | When |
|---|---|
| `canvas.frame(seconds: real)` | before each new picture; seconds since the last one, at most 0.1 |
| `canvas.touched(x: real, y: real)` | a finger comes down |
| `canvas.moved(x: real, y: real)` | it moves |
| `canvas.released(x: real, y: real)` | it goes up |
| `canvas.sized(width: real, height: real)` | the size changed, for example because the phone was turned |

```
dock canvas

body Dot {
  on follow(x: real, y: real) {
    canvas.clear(canvas.color(8, 10, 24))
    canvas.circle(x, y, 40.0, canvas.color(90, 209, 255))
  }
}

mission {
  dot = launch Dot
  link canvas.touched -> dot.follow
  link canvas.moved -> dot.follow
}
```

A drawing appears once every waiting signal has been handled, so half-finished ones are never
seen. The program keeps running while a living body is linked to the canvas. Link `frame` only
when something moves by itself, because it keeps the phone busy.

## Sound, music and the phone

These docks only work in Android apps for now. Loudness goes from 0.0 to 1.0. Names are of
files from the folder given to `--with`; using one that isn't there stops the program.

| Action | What it does |
|---|---|
| `sound.tone(pitch, seconds, loudness)` | a note that fades away; 440.0 is an A |
| `sound.slide(from, to, seconds, loudness)` | the same, but the pitch moves |
| `sound.noise(seconds, loudness)` | a hiss, for crashes and wind |
| `sound.play(name, loudness)` | a short sound file |
| `music.ask()` | asks to see the phone's music; the answer comes as `music.allowed` |
| `music.allowed()` | whether that is allowed, as `truth` |
| `music.songs()` | every song by title, as `list of whole`; empty if not allowed |
| `music.title(song)`, `artist`, `album` | `text`, empty if unknown; first use `songs()` |
| `music.seconds(song)` | how long it is, as `real` |
| `music.cover(song)` | its picture for the canvas, or 0; only the last 16 are kept |
| `music.play(song)`, `music.play_file(name)` | plays from the start, instead of what was on |
| `music.pause()`, `music.resume()` | `resume` starts over if it had ended |
| `music.seek(seconds)` | moves to that place |
| `music.position()`, `music.length()` | in seconds, as `real` |
| `music.playing()` | `truth` |
| `music.volume(loudness)`, `music.repeat(truth)` | also for what is played later |
| `phone.buzz(seconds)` | shakes the phone, at most 10 seconds |
| `phone.stay_awake(truth)` | keeps the screen on while the app is open |
| `phone.close()` | closes the app |

Tones last at most 5 seconds. The first use of a sound can take a moment.

Programs that also use the canvas can link these signals:

| Signal | When |
|---|---|
| `music.allowed(yes: truth)` | after `music.ask()` |
| `music.finished()` | the music ended, or could not be played |
| `phone.hidden()`, `phone.shown()` | the app went out of sight, or came back |
| `phone.back()` | the back button; without a link it closes the app |

No frames are sent while the app is out of sight. Music plays on, but Android may stop the
program itself after a while, so the next song may not start until the app is back.

## Built-in functions

| Function | Gives |
|---|---|
| `length(list or text)` | `whole` |
| `letters(text)`, `split(text, separator)` | `list of text` |
| `join(list of text, separator)` | `text` |
| `is_whole(text)`, `is_number(text)` | `truth` |
| `to_whole(real or text)` | `whole`; drops decimals; stops the program on bad text |
| `to_real(whole or text)` | `real` |
| `round(real)` | `whole`; halves go away from zero |
| `sqrt(real)` | `real` |
| `sin(degrees)`, `cos(degrees)` | `real` from `real` |
| `abs(n)`, `min(a, b)`, `max(a, b)` | same number type as given |

## Reserved words

`dock shape fn body emits on mission launch link send emit set add to if else while for
in return stop skip true false and or not mod list of self orbit`

## Commands

`perigee run`, `build`, `check`, `format` and `core` each take a file. `perigee spec` prints
this reference.

`perigee build file.peri` makes a program for the kind of computer you are using. To choose
another, add one of these. Any of them can build for the others.

| Option | Makes a program for |
|---|---|
| `--for linux` | 64-bit Linux on Intel or AMD chips (x86-64) |
| `--for linux-arm` | 64-bit Linux on ARM chips, such as a Raspberry Pi with a 64-bit system |
| `--for windows` | 64-bit Windows on Intel or AMD chips |
| `--for android` | an app (APK) for 64-bit phones and tablets with Android 7 or later |

The program is named `file`, `file.exe` for Windows or `file.apk` for Android, unless you add `-o name`. It behaves the same as `perigee run` and needs nothing else installed. The
one difference is how deeply functions can call themselves before the program is stopped.

### Android apps

An app shows its text on the whole screen, with a keyboard of its own when the program uses
`keyboard.ask`. Drag to scroll. It stays open after the mission ends, until it is closed.
The `files` dock works in the app's private folder.

| Option | Meaning | Without it |
|---|---|---|
| `--name "My Game"` | the name under its icon | the file's name |
| `--id com.example.game` | the id phones know it by; never change it later | made from the file's name |
| `--version 1.2.3` | its version; phones refuse an older one as an update | `1.0.0` |
| `--icon picture.png` | its picture: a square PNG, 48 to 1024 dots wide; phones may cut off the edges | a planet |
| `--with folder` | pictures and sounds to pack in, also from folders inside it | nothing |
| `--key my.key` | the file with your signing key | `.perigee/android.key` in your home folder |

The key file is made the first time. Keep it private and keep a copy: an update must be signed
with the same key as the app it replaces.

### Open and sealed builds

Builds are sealed unless you ask for an open one:

| Build | Command | Source inside | Problem messages show |
|---|---|---|---|
| sealed | `perigee build file.peri` | no | line and column numbers |
| open | `perigee build --open file.peri` | all of it, comments included | the file name and source line |

`perigee decompile program` prints the source of an open build in the standard style. Add
`-o name.peri` to save it instead; it never replaces an existing file.

`perigee check --json file.peri` prints problems as data:

```
{
  "perigee": "0.10.0",
  "file": "file.peri",
  "ok": false,
  "problems": [
    {"kind": "name", "line": 4, "column": 15, "message": "there is nothing called 'hul' here", "hint": "did you mean 'hull'?", "source": "  screen.show(hul)"}
  ]
}
```

`kind` is one of `syntax`, `name`, `type`, `rule` or `running`. `hint` can be `null`.
A syntax problem hides later ones; otherwise all problems are listed. With `run --json`,
problems go to error output so they don't mix with what the program shows.
