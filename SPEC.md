# Perigree language reference, v0.11.0

Perigree is a statically typed language. A program is a set of bodies (objects with private
data) that communicate by signals (messages). This file describes the whole language.
Source files end in `.peri`.

## A program

The top level can contain `dock`, `use`, `shape`, `fn` and `body`, plus exactly one `mission`, in
any order. The program starts at the mission. Write one statement per line, without semicolons.
Comments start with `//` and sit on their own line or at the end of a line.

Names of shapes and bodies start with a capital letter. All other names must not.

### Several files

`use "parts/stars.peri"` brings in everything from another file: its docks, shapes, functions
and bodies. The path starts from the folder of the file that says it. Each file comes in once,
however often it is used, and only the program's own file has a mission. All names are shared,
so two files can't both define `Star`.

Names at the top hold for the whole program and never change, so they suit pins, sizes and texts that you may want to change later.
Each is a number, a text, `true` or `false`, written out. Nothing else in the program can have the same name.

```
dock pins

light = 8
low = true

mission {
  pins.turn(light, not low)
}
```

## Types

| Type | Holds | Example |
|---|---|---|
| `whole` | 64-bit whole number | `42`, `1_000_000` |
| `real` | 64-bit decimal number | `3.5`, `4.0` |
| `text` | text | `"hull at {hull}"` |
| `truth` | true or false | `true` |
| `list of T` | items of one type | `[1, 2]`, `[] of whole` |
| `table of K to V` | values found by a key | `["Ana" to 31]`, `table of text to whole` |
| `field of K` | many small numbers of one kind | `field of f32 with 1000`, see Fields |
| a shape's name | a group of named values | `Planet { name = "Mars" }` |
| a body's name | a launched body | `launch Probe` |

Types are fixed and checked before running. A variable's type
comes from its first value. Parameters and shape fields must state their type. There are no
automatic conversions.

Lists, tables and shapes are copied when stored or sent, so changing one never affects another.
Bodies are not copied.

`{ }` inside text inserts a value, which may have text of its own: `"{ages["Ana"]}"`.
Escapes: `\n \t \r \" \\ \{ \}`.

## Statements

```
speed = 5                    // create a variable
set speed = speed + 1        // change one (also: set a[0] = 1, set p.name = "x")
add 7 to numbers             // put an item at the end of a list
remove numbers[0]            // take an item out; the ones after it move up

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
pledge speed > 0             // stop the program if this isn't true; see Pledges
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
- `==` compares lists, tables and shapes by their contents, and bodies by which one they are.

## Tables

A table leads from keys to values. Keys are `text` or `whole`, and each one is there once.

```
ages = ["Ana" to 31, "Bo" to 7]        // or empty: ages = table of text to whole
set ages["Cy"] = 50                    // adds a key, or replaces what it leads to
remove ages["Bo"]                      // does nothing if the key isn't there

screen.show(ages["Ana"])
for name in keys(ages) {
  screen.show("{name} is {ages[name]}")
}
```

`has(ages, "Ana")` says whether a key is there, `length(ages)` how many there are, and
`keys(ages)` lists them in the order they were added. Asking for a key that isn't there stops
the program, unless an `else` says what to do. Finding a key is fast, however large the table.
Tables are the same if the same keys lead to the same values, in any order.

## When something goes wrong

Most mistakes stop the program with an explanation. Where a problem is to be expected, `else`
says what to do instead. It works right after something that can fail: a list position or table
key, `to_whole(...)`, `to_real(...)`, `read ... from`, `web.read(...)`, `keyboard.ask(...)`,
actions that use files, and your own functions that use `fail`.

```
age = ages["Zoe"] else 0                       // another value
best = to_whole(files.read("best.txt") else "0") else 0

story = files.read(path) else problem {        // or steps; 'problem' is a text that says why
  screen.show("Sorry, {problem}")
  return
}
files.save("log.txt", story) else { }          // or nothing at all
```

- When the value is needed afterwards, the steps must end with `return`, `stop` or `skip`.
- In a longer calculation, put brackets around the part: `(ages["Zoe"] else 0) + 1`.
- For `a[1].name[2] else ...`, a problem at any step counts. Problems in the positions or in
  the values given to a function don't: those still stop the program.

A function says that it can't do its work with `fail` and the reason:

```
fn half(n: whole) -> whole {
  if n mod 2 != 0 {
    fail "{n} is odd"
  }
  return n / 2
}

mission {
  a = half(7) else 0
  b = half(9)                     // without 'else', the program stops here: 9 is odd
}
```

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

Change a field with `set earth.distance = 1.0`. Making a shape needs every field. Leave out `->` when a function returns nothing.
Functions can use docks but can't `launch`, `link`, `send` or `emit`.

### Saving shapes

`to_json(value)` turns a shape, list or table into a text, and `read` turns it back:

```
files.save("planets.json", to_json(planets))
planets = read list of Planet from files.read("planets.json") else [] of Planet
```

- The text is JSON, which most other programs and websites can read too.
- Fields that are missing in the text get 0, `""`, `false` or nothing in them, so files that
  were saved by an older version of a program still work. Unknown fields are left out.
- A field of the wrong type is a problem, which says where it is. An `else` covers both the file and
  what is in it, as above.
- Lists and tables inside other lists and tables need a shape around them.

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

## Tests

A test is a small part of a file that says what should happen. It lives beside what it is about, and never ends up in a finished program.

```
fn total(all: list of whole) -> whole {
  sum = 0
  for n in all {
    set sum = sum + n
  }
  return sum
}

test "it adds up" {
  expect total([1, 2, 3]) == 6
}

test "the order doesn't matter" for any a: whole, b: whole {
  if abs(a) > 1000000 or abs(b) > 1000000 {
    return
  }
  expect total([a, b]) == total([b, a])
}
```

`perigree test file.peri` runs the tests of a file and of the files it uses. `perigree check` looks for mistakes in them too. A file with tests doesn't need a mission.

**Nothing in a test is real.** It has files, time, dice and pins of its own, and they are new for each test. So a test can't break anything, needs no internet,
and gives the same each time.

| In a test | What it does |
|---|---|
| `expect total(a) == 6` | has to be true. First, all signals on their way arrive |
| `lamp.brightness` | tests may look inside bodies |
| `clock.wait(5.0)` | 5 seconds pass at once, and what was to ring rings |
| `pretend files.read gives "a", "b"` | what an action gives: "a" the first time, "b" from then on |
| `pretend files.read fails "no disk"` | the action fails, with this reason |
| `pretend web.answered("news", "...")` | a signal of a dock comes now |
| `did web.get("news", "https://...")` | `truth`: was this action used, with these values? `did web.get` is for any values |
| `cut { }` | the power goes in there; see below |

Actions of all docks do nothing here unless they are pretended. Those that give a value need a `pretend`, except for the clock, dice, pins, files, and
`vault.lock`, `unlock`, `keep`, `kept` and `drop`. Tests can't work with fields yet.

### Made-up values

`for any` makes up 300 different values, small ones first: empty texts, letters like é and 🚀, zero, numbers below zero, and now and then the largest there are. If one goes wrong,
it looks for the simplest one that still does, and shows that. `return` leaves out values that the test isn't about. If all of them are left out, the test counts as bad.

Values can be texts, numbers, truths, lists, tables and shapes. The same test makes up the same values each time. `--seed 7` makes up others, and
`--tries 5000` more of them.

### Pulling the plug

```
test "it remembers, whenever the power goes" {
  files.save("lamp.txt", "40")
  cut {
    files.save("lamp.txt", "70")
  }
  expect files.read("lamp.txt") == "40" or files.read("lamp.txt") == "70"
}
```

This runs again and again. Each time the power goes at another change to a file inside `cut`: right before it, and in the middle of it, when a file is empty, half written
or lacks its last byte. The steps after `cut` are what happens when the program starts again: all bodies are gone, and only files are left.

The test above goes wrong, because `files.save` empties a file before it writes. `save_safely(path, words)` writes a new file beside the old one and then puts it in
its place, so there is always a whole one. It needs `dock files` and can fail like `files.save`. In real life, a disk may still keep something back that it says it
has written.

### Every order

`test "..." in any order { }` tries all orders in which signals can arrive, and says which one went wrong. Two signals from one body to the same other body always stay in order, as
they do in any program. Those from docks and from the test itself come in every order. After 5,000 orders it stops, and says that there are more. The same goes for `cut`.

### A crash becomes a test

`perigree test --keep trip.flight file.peri` puts a recording beside the program and adds a line like this at the end of it:

```
test "what happened in trip" from "trip.flight"
```

Such a test plays the recording; see The flight recorder. It is good once the program gets past what stopped it then, so the same crash can't come back unnoticed.

`--only words` runs only tests with these words in their names, and `--json` gives the results as data.

## Pledges

A pledge is something that is always true. If it isn't, the program stops at once and says what broke it, instead of going on with something wrong.

```
body Lamp {
  brightness = 0
  pledge brightness >= 0 and brightness <= 100

  on dim(level: whole) {
    set brightness = level
  }
}

fn share(piece: whole, all: whole) -> whole {
  pledge all > 0
  return piece * 100 / all
}
```

A pledge in a body holds after each `on`, and when it is launched on a line of its own. Inside an `on` it may be broken for a while. A pledge among the steps of a function or an `on` is
looked at right there. After `dim(140)`, this program says: `'on dim' of Lamp broke the pledge 'brightness >= 0 and brightness <= 100': brightness is 140`.

Pledges work in every program and on small chips, not only in tests. An `else` can't catch them: a broken pledge is a mistake in the program and not something that can happen. For
what people type, or what comes from outside, use `if` and `fail`.

## Secrets

`secret(text)` puts a password or key in a `Secret`. Wherever a program shows it, also inside a list or a shape, it says `<hidden>`. Only `reveal(secret)` gives what is inside,
so it is easy to find all places where that happens.

```
key = secret(files.read("key.txt") else "")
screen.show("The key is {key}")          // The key is <hidden>
web.ask("a", "GET", address, ["Authorization" to "Bearer {reveal(key)}"], "")
```

A `Secret` has no JSON. What is read inside the brackets of `secret(...)`, as above, also stays out of recordings: they have stars in its place, as many as it had bytes. What was read before
and only then put in a secret is in the recording. This keeps secrets out of sight. It doesn't lock them: that is what the vault is for.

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
| `clock` | `clock.now()` gives milliseconds since 1970 as `whole`; `clock.local()` the same, moved to the time zone here, to show with `date_of`; `clock.ticks()` billionths of a second from some moment on, which never jump, to measure how long something takes; `clock.wait(seconds)`, `clock.ring(name, seconds)` and `clock.forget(name)`, see below; `clock.frozen()`, `clock.cause()` and `clock.memory()`, see When a program hangs |
| `dice` | `dice.roll(low, high)` gives a random `whole` from low to high, and `dice.share()` a `real` from 0 up to, but not including, 1; not for secrets. `dice.seed(number)` begins a row that is the same each time and on every system, and `dice.place()` says where in it the dice are: seeding with that goes on from there |
| `files` | see below |
| `canvas` | see The canvas |
| `sound`, `music`, `phone` | see Sound, music and the phone |
| `widget` | see Other apps and the home screen |
| `page` | see Web pages in the app |
| `fx`, `photos`, `videos`, `camera`, `codes` | see the parts with those names; `codes` is with the camera |
| `web` | see The web |
| `forge` | see The forge |
| `bridge` | see The bridge |
| `recall` | see Memory that can be searched |
| `race` | see The first answer wins, with the web |
| `harbor` | see The harbor |
| `tools` | see Running other programs |
| `portal` | see Portals |
| `pins`, `sensors`, `motors`, `lights`, `display`, `cable`, `wifi` | see Small chips |

`clock.wait(seconds)` does nothing for that long. The whole program waits, also its canvas and its signals. To let
the rest go on, use `clock.ring`.

`clock.ring(name, seconds)` sends the signal `clock.rang(name: text)` after that time, once. A new one
with the same name replaces the old one, and `clock.forget(name)` cancels it. The program keeps
running until all have rung. To repeat something, ring again each time:

```
dock screen, clock

body Beacon {
  on rang(name: text) {
    screen.show("beep")
    clock.ring(name, 1.0)
  }
}

mission {
  beacon = launch Beacon
  link clock.rang -> beacon.rang
  clock.ring("beep", 1.0)
}
```

| Files action | What it does |
|---|---|
| `files.exists(path)` | gives `truth`: is there a file or folder here? |
| `files.read(path)` | gives everything in a text file as `text` |
| `files.save(path, text)` | makes a file, or replaces what is in it |
| `files.append(path, text)` | adds to the end of a file, making it if needed |
| `files.remove(path)` | deletes a file, or an empty folder, for good |
| `files.list(path)` | gives the names in a folder, sorted, as `list of text` |
| `files.make_folder(path)` | makes a folder |
| `files.packed(name)` | gives the text in a file from the folder given to `--with` |
| `files.unpack(name, path)` | saves any file from the folder given to `--with` as a file of its own, and gives its size |
| `files.full(path)` | gives the path with all folders in front, for other programs |
| `files.read_base64(path)` | gives any file as a text of letters and digits, as many websites want it |
| `files.save_base64(path, letters)` | the other way around: saves such a text as the file it stands for, and gives its size |
| `files.size(path)` | how many bytes a file has, or -1 if it isn't there |
| `files.room()` | how many bytes are free where the app keeps its files |
| `files.part(path, from, count)` | a part of a file as letters and digits, from byte `from` on; empty after its end. For files that are too large for one text |
| `files.more(path)`, `files.line(path)` | whether a file has another line, and that line; see below |
| `files.close(path)` | ends reading lines before the last one |
| `files.add_base64(path, letters)` | adds such a part to the end of a file, making it if needed, and gives how many bytes that were |
| `files.zip(folder, path)` | puts everything in a folder into a new zip, and gives how many files that were |
| `files.unzip(zip, folder)` | takes everything out of a zip, and gives how many files that were |
| `files.allow(path)` | lets a file run as a program, which Linux doesn't do with new ones |
| `files.move(from, to)` | moves or renames a file, replacing what was at `to` |

Paths are `text`. Files hold UTF-8 text, and nothing is added or changed, so write `\n` where
a line should end. If an action fails, the program stops and says why, unless an `else`
follows; see When something goes wrong.

To read a file of any size, take it line by line. Only one line at a time is in memory:

```
dock files, screen

mission {
  count = 0
  while files.more("log.txt") {
    if has(files.line("log.txt"), "error") {
      set count = count + 1
    }
  }
  screen.show("{count} errors")
}
```

After the last line, `files.more` closes the file, and the next question begins at the top again. If you want to stop
earlier, use `files.close(path)`. Up to 32 files can be open like that, and a line can have up to 64 MB. A line that isn't text is
a problem of its own, so `files.line(path) else ""` passes over it.

`files.unzip` never puts anything outside the folder, whatever the zip says. It makes that folder if
needed, and replaces files with the same names. Zips can have up to 5000 files and 500 MB. If a zip turns
out to be damaged halfway, some files may be there already. Links inside the folder are made as links, except on
Windows, where they become small files with the path in them.

## The canvas

`dock canvas` gives a program something to draw on: the whole screen of a phone, or a window on
Linux and Windows. It doesn't work together with `keyboard`. What `screen` shows still goes to
the terminal on a computer; in an app it is only seen if the program stops with a problem.

Places and sizes are `real`, in points: 160 to an inch on every phone, and 96 to an inch on a
computer. The top left is 0, 0,
and down is larger. Later drawings cover earlier ones, and stay until something covers them.

| Canvas action | What it does |
|---|---|
| `canvas.window(width, height)` | gives the window this size; does nothing on a phone |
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
| `canvas.triangle(x1, y1, x2, y2, x3, y3, color)` | a filled triangle |
| `canvas.text_width(text, size)` | how wide those letters are, as `real` |
| `canvas.only(x, y, width, height)` | from now on, only draws inside this part |
| `canvas.everywhere()` | draws everywhere again |
| `canvas.typing(truth)` | on a phone, shows or hides a keyboard that Perigree draws; does nothing on a computer |

Pictures are PNG or JPEG files, or on phones also WebP, from the folder given to `--with` when building:

| Canvas action | What it does |
|---|---|
| `canvas.load(name)` | gives a picture, as a `whole`; loading it again costs nothing |
| `canvas.picture(picture, x, y, width, height)` | draws it, from its top left corner |
| `canvas.disc(picture, x, y, radius, degrees)` | draws a round piece from its middle, turned |
| `canvas.picture_width(picture)`, `picture_height` | its size in its own dots, as `whole`; 0 if there is no picture |
| `canvas.open(path)` | gives a picture from a file, such as one that `web.save` made; can fail |
| `canvas.save(picture, path)` | saves a picture or a layer as a JPEG file, and gives its size in bytes; can fail |
| `canvas.dots(picture, width, colors)` | a picture out of a `list of whole` with a color for each dot, row after row, `width` in each row. 0 as the picture makes a new one, and gives it; any other puts the new dots into that one. Gives 0 if it has fewer than 2 rows or columns, or more than 8192 |
| `canvas.colors(picture)` | the other way around: the colors of all dots of a picture, as `list of whole` |
| `canvas.forget(picture)` | frees the memory of a picture; don't use it afterwards |

With `canvas.dots` a program can paint anything dot by dot, also many times a second: keep the picture and give it new dots each
time. Colors come from `canvas.color` and `canvas.see_through`, or put them together: red + 256 * green + 65536 * blue + 16777216 *
how much it covers, each from 0 to 255. A picture that is smaller than where you draw it is made larger smoothly, so half as many dots across
often look nearly as good and take a quarter of the time.

JPEG photos that say how the camera was held are turned the right way up.

### Gradients

A gradient is used in the place of a color, in every shape, in letters and in `canvas.clear`:

| Canvas action | What it gives |
|---|---|
| `canvas.linear(x1, y1, x2, y2, colors)` | goes from the first color at x1, y1 to the last at x2, y2 |
| `canvas.radial(x, y, radius, colors)` | goes from the middle out to the radius |
| `canvas.sweep(x, y, degrees, colors)` | goes around a point clockwise, beginning at these degrees; 0 is to the right |

`colors` is a `list of whole` with evenly spaced colors, and some can be see-through. `canvas.see_through` also works
on a whole gradient. Places are those of the canvas and not of the shape. Make gradients where you use them:
asking for the same one again costs nothing, but only the last 64 are kept. A glow can't have one.

```
sky = canvas.linear(0.0, 0.0, 0.0, canvas.height(), [canvas.color(8, 6, 30), canvas.color(120, 30, 140)])
canvas.clear(sky)
```

### Curves

Any other shape is a path. Begin with `canvas.new_path()`, add to it, and then fill it, draw its line, or both:

| Canvas action | What it does |
|---|---|
| `canvas.new_path()` | forgets the path before |
| `canvas.move_to(x, y)` | begins a part here; a path can have several |
| `canvas.line_to(x, y)` | adds a straight line |
| `canvas.curve_to(x1, y1, x, y)` | adds a curve to x, y that is pulled towards x1, y1 |
| `canvas.bend_to(x1, y1, x2, y2, x, y)` | the same with two places that pull, one near each end |
| `canvas.arc_to(x, y, radius, from, degrees)` | adds part of a circle around x, y; clockwise, or the other way below 0 |
| `canvas.close_path()` | goes back to where this part began |
| `canvas.fill(color)` | fills the path |
| `canvas.stroke(thickness, color)` | draws its line, with round ends and corners |

A part inside another that goes around the other way is a hole.

### Letters

- `canvas.bold(true)` makes the built-in letters bold, until `canvas.bold(false)`.
- `canvas.font(name)` gives a font from the folder given to `--with`, as a `whole`. It must be a TrueType font (`.ttf`).
- `canvas.use_font(font)` uses it for `canvas.write` and `canvas.text_width` from then on, and `canvas.use_font(0)` goes
  back to the built-in letters. For bold letters of a font, pack its bold file. Letters that a font doesn't have
  show its empty box. Check that a font's license lets you share it.

### Layers

What takes long to draw but rarely changes, like a background, can be drawn once on a layer:

- `canvas.layer(width, height)` gives a black picture to draw on, as a `whole`, or 0 if there are too many pictures.
- `canvas.draw_on(layer)` makes all drawing go there, and `canvas.draw_on(0)` back to the screen. `canvas.width()`
  and `canvas.height()` are the layer's meanwhile. When the screen is shown, drawing goes back by itself.
- Draw it with `canvas.picture`. At its own size that is very fast. Free it with `canvas.forget`.

Layers are solid: they can't be see-through. `examples/nebula.peri` uses all of this.

### Signals

The canvas also sends signals, which are linked like a body's:

| Signal | When |
|---|---|
| `canvas.frame(seconds: real)` | before each new picture; seconds since the last one, at most 0.1 |
| `canvas.touched(x: real, y: real)` | a finger comes down |
| `canvas.moved(x: real, y: real)` | it moves |
| `canvas.released(x: real, y: real)` | it goes up |
| `canvas.sized(width: real, height: real)` | the size changed, for example because the phone was turned |
| `canvas.hovered(x: real, y: real)` | a computer's mouse moves without its button |
| `canvas.pressed(key: text)` | a key of a computer's keyboard went down |
| `canvas.lifted(key: text)` | it came up |
| `canvas.scrolled(amount: real)` | the mouse wheel turned; positive moves down a page |
| `canvas.typed(letter: text)` | a letter was typed, with capitals and accents as on the keyboard |

On a computer, the left mouse button counts as a finger. Keys are called by what is on them, in
small letters, like `"a"` and `"7"`, or by name: `left`, `right`, `up`, `down`, `space`, `enter`,
`escape`, `backspace`, `tab`, `shift` and `control`.

More names are `home`, `end`, `page_up`, `page_down`, `delete`, `alt` and `f1` to `f12`.

On a computer, `phone.copy` and `phone.paste` use the clipboard, so other programs get what you copied and the other
way round, up to 200,000 bytes on Linux. When someone closes the window, `phone.hidden` comes first, so a program can
still save; it has two seconds for that.

To let people type, call `phone.keyboard(true)` for the keyboard they are used to, or
`canvas.typing(true)` for one that Perigree draws. Add each `canvas.typed` to a text, and watch
`canvas.pressed` for `"backspace"` and `"enter"`. A phone's keyboard sends these two as well. While it
is there, the canvas is less high, and `canvas.sized` says so. `examples/release_radar.peri` does all this.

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
seen. The program keeps running while a living body is linked to the canvas, and its window or
screen stays until someone closes it. Link `frame` only
when something moves by itself, because it keeps the phone busy. A finger can move faster than pictures are
drawn; `moved` then only comes with the newest place.

## Sound, music and the phone

`music` and `fx` work on phones, Linux and Windows. On a computer, `sound`, `phone.open()` and
`phone.close()`, `notify`, `pick` and `export` work, and the other actions of `phone` do nothing. Loudness goes from 0.0 to 1.0. Names are of
files from the folder given to `--with`; using one that isn't there stops the program.

| Action | What it does |
|---|---|
| `sound.tone(pitch, seconds, loudness)` | a note that fades away; 440.0 is an A |
| `sound.slide(from, to, seconds, loudness)` | the same, but the pitch moves |
| `sound.noise(seconds, loudness)` | a hiss, for crashes and wind |
| `sound.play(name, loudness)` | a short sound file; computers only play WAV |
| `music.ask()` | asks to see the phone's music; the answer comes as `music.allowed` |
| `music.allowed()` | whether that is allowed, as `truth` |
| `music.songs()` | every song by title, as `list of whole`; empty if not allowed |
| `music.folder(path)` | where `songs()` looks on a computer, instead of the system's folder for music; nothing on phones |
| `music.title(song)`, `artist`, `album` | `text`, empty if unknown; first use `songs()` |
| `music.seconds(song)` | how long it is, as `real` |
| `music.cover(song)` | its picture for the canvas, or 0; only the last 16 are kept |
| `music.ready(song)` | whether `music.cover` can give it without waiting, as `truth`. If not, a phone begins to get it in the background, one at a time, so ask again in a later frame. Use this while something moves |
| `music.file(song)` | its file with the folders it is in |
| `music.added(song)` | when it came to the phone, in milliseconds since 1970; on a computer when the file last changed |
| `music.track(song)` | which one it is on its album, as `whole`, or 0 |
| `music.genre(song)` | its genre as `text`, or empty; on phones from Android 11 on |
| `music.size(song)` | how many bytes its file has, or 0 if that is unknown |
| `music.words(song)` | the lyrics that are inside its file, or empty; MP3, FLAC and M4A |
| `music.remove(song)` | deletes it; the answer comes as `music.removed`. Android asks the phone's owner first, and computers put it in the trash, without asking |
| `music.remove_all(songs)` | the same for a `list of whole`, with one question for all of them |
| `music.copy(song, path)` | copies a song to a file of your own, and gives `truth`: did it work? |
| `music.keep(path, name)` | copies a file into a folder with the app's name inside Music, and gives `truth`: did it work? On phones from Android 10 on |
| `music.play(song)`, `music.play_file(name)` | plays from the start, instead of what was on. A phone gets the song ready in the background; until then `music.length()` is 0 |
| `music.radio(address)` | plays an MP3, AAC or Ogg stream from the web; the answer comes as `music.tuned` |
| `music.save_wav(from, path)` | turns a song file into a WAV file, and gives its size; a problem if it isn't music |
| `music.pause()`, `music.resume()` | `resume` starts over if it had ended; a radio goes on with what is live by then |
| `music.seek(seconds)` | moves to that place |
| `music.position()`, `music.length()` | in seconds, as `real` |
| `music.playing()` | `truth` |
| `music.volume(loudness)`, `music.repeat(truth)` | also for what is played later |
| `music.background(truth)` | music goes on out of sight, with buttons for it; see below |
| `music.label(title, artist)` | what others show as playing; songs set this by themselves, and this counts until the next one |
| `music.picture(path)` | the picture that goes with it, from a PNG or JPEG file; `""` for the song's own |
| `music.buttons(names)` | up to two more buttons where others see the music; see below |
| `phone.buzz(seconds)` | shakes the phone, at most 10 seconds |
| `phone.stay_awake(truth)` | keeps the screen on while the app is open |
| `phone.volume()`, `phone.set_volume(loudness)` | how loud the phone plays music, from 0.0 to 1.0; -1.0 on computers |
| `phone.metered()` | whether the internet costs by how much is used, like mobile data, as `truth`; also `true` without any |
| `phone.country()` | the country in the phone's settings, like `CA`, or empty |
| `phone.dark_signs(truth)` | whether the clock and signs at the edge of the screen are dark, for apps with a light page |
| `phone.back_leaves(truth)` | whether going back leaves the app right now. From Android 14 on, a swipe then shows what is behind the app, and `phone.back` only comes after `false`, so say it at the start and whenever it changes. On older phones `phone.back` always comes |
| `phone.open(address)` | shows a page in the browser; also works on computers |
| `phone.small(width, height)` | makes the app a small window on top of others, in this shape; `canvas.sized` says when. Videos do this by themselves when someone leaves them |
| `phone.hide()` | goes out of sight without closing, like the home button |
| `phone.close()` | closes the app |
| `phone.notify(name, title, text)` | shows a notification; another with the same name replaces it |
| `phone.remind(name, time, title, text)` | the same at a later `time`, in milliseconds since 1970, even if the app is closed by then |
| `phone.keyboard(truth)` | shows or hides the phone's own keyboard |
| `phone.copy(text)`, `phone.paste()` | puts a text on the clipboard, or gives the one there |
| `phone.share(words)` | lets someone send a text to another app; computers put it on the clipboard |
| `phone.install(path)` | asks whether to install an app; the answer comes as `phone.installed` |
| `phone.preview(path)` | shows a program built with `--preview` on top of this app; see Previews |
| `phone.forget(name)` | takes back a notification or reminder |
| `phone.work(text)`, `phone.rest()` | keeps the app working out of sight, until `rest`; the text says why |
| `phone.pick(path, kind)` | lets someone choose a file, and copies it to `path` |
| `phone.export(path, name)` | lets someone choose where to save a copy of the file at `path` |

Tones last at most 5 seconds. The first use of a sound can take a moment.

Programs that also use the canvas can link these signals:

| Signal | When |
|---|---|
| `music.allowed(yes: truth)` | after `music.ask()` |
| `music.finished()` | the music ended, or could not be played |
| `music.removed(done: truth)` | after `music.remove`; use `music.songs()` for the new list |
| `music.tuned(worked: truth, problem: text)` | a radio station plays now, or can't be played |
| `music.on_air(title: text)` | a station plays something else now; most of them say what, some don't |
| `phone.hidden()`, `phone.shown()` | the app or window went out of sight, or came back |
| `music.next()`, `music.previous()` | someone wants another song, with a button outside the app |
| `music.pressed(name: text)` | someone used one of the buttons from `music.buttons` |
| `phone.picked(path: text, name: text)` | after `phone.pick`: where the copy is and what the file was called; both empty if nothing was picked |
| `phone.exported(done: truth)` | after `phone.export` |
| `phone.installed(done: truth, problem: text)` | after `phone.install` |
| `phone.previewed(worked: truth)` | a preview was closed; `false` if the phone couldn't show it |
| `music.plugged(name: text, wireless: truth)` | headphones, a speaker or a car was connected to the phone while the app runs |
| `phone.back()` | the back button, which closes an app without this link, or Escape |

No frames are sent while the app is out of sight. Android stops apps that nobody sees after a
while, unless they say why they go on:

- **Music:** after `music.background(true)`, the song is in the notifications and on the locked
  screen, with buttons. Playing, pausing and moving through the song work by themselves, also from
  headphones. For the other buttons, link `music.next` and `music.previous`. Music pauses for calls
  and when headphones are pulled out. It also goes on when someone swipes the app away while it plays;
  opening the app then comes back to the same program. `music.buttons(["heart", "shuffle on"])` adds buttons of your own, and
  `music.pressed` says which was used; then set them again as they should look now. There are `"heart"`,
  `"heart on"`, `"shuffle"`, `"shuffle on"`, `"repeat"`, `"repeat on"` and `"repeat one"`; other names show nothing.
- **Other work**, such as a long upload: use `phone.work("Uploading photos")` and `phone.rest()`.

Notifications need permission since Android 13. The app asks the first time. Reminders are lost
when the phone restarts, and can come some minutes late.

`kind` in `phone.pick` limits what is shown on phones, as in `"image/*"`, `"application/zip"` or `"*/*"`.
On Linux, choosing files uses `zenity` or `kdialog`, and notifications `notify-send`; most desktops
have them.

On Android, Perigree plays AAC and MP3 streams itself, and Android's player gets the others.

Playlists (`.m3u`, `.pls`) aren't stations: get them with the web dock and give `music.radio` an address
from inside. `examples/deep_radio.peri` is a whole radio.

On computers, Perigree takes songs apart by itself: MP3, M4A with AAC, FLAC, WAV, and Ogg with Vorbis or Opus
(`.ogg`, `.oga`, `.opus`), and MP3, AAC, Ogg Vorbis or Ogg Opus for radio. Of AAC files made to be very small
(HE-AAC), the highest tones are missing. Opus made for speech or at low bitrates (below about 64 kbps) uses a voice
mode (SILK) that isn't there yet: those moments are silent. `music.background` and `music.label` do nothing there, and `music.ask` always says yes. If there
is no sound card, songs still run and end as if there were.

## Other apps and the home screen

All of this is for phones. On computers, these actions do nothing and give `false`, 0 or an empty table.

### What others ask

Other apps can share something with yours, or ask it to do something. Say which with `--answers` when you build:

| `--answers` | When |
|---|---|
| `share` | someone shares a text or link and picks your app |
| `play` | an assistant is asked to play something |
| `com.example.game.START` | another app asks for exactly this; use names that begin with your app's id |

For several, put commas between them. Each comes as the signal `phone.asked(what: text, about: table of text to text)`.
`what` is what stands in the table above, and `about` has what came along. The names there are in small letters and
without what is before the last dot: a shared text is `about["text"]`, and what to play is `about["query"]`.

If your app was closed, this opens it. **Any app can ask anything**, so check what comes, and don't do anything
important without asking the person.

### Asking others

| Phone action | What it does |
|---|---|
| `phone.has(app)` | whether the app with this id is on the phone, as `truth` |
| `phone.tell(app, what, words, numbers)` | tells an app something without opening it, as `truth`: is it there? It must listen for `what`. `words` is a `table of text to text` and `numbers` a `table of text to whole` |

Android only lets an app see others that it names when it is built: `--knows com.example.other`, with commas for several.

### The widget

A program with `dock widget` can be put on the home screen. The widget is a picture, usually a layer:

| Widget action | What it does |
|---|---|
| `widget.width()`, `widget.height()` | how large it is there, as `real`, or 0 if nobody put it there |
| `widget.show(picture, columns, rows)` | shows a picture, and splits it into that many parts to touch, up to 12 by 8 |
| `widget.buttons(parts)` | which parts are buttons, as a list of `whole`: counted from 0, row by row |

The signal `widget.changed()` says that it was put there or has another size, and
`widget.touched(column: whole, row: whole)` that a part was touched, counted from 0. `--widget 4x2` is how many places it
takes at first; without it, that is 4x1. People can always change that. The corners are made round.

Show it again only when something changed. If the app isn't running, the widget keeps its last picture, and touching
it opens the app, which then gets `widget.touched`.

Call `widget.buttons` before `widget.show` if some parts should work without opening the app, like play and pause. Then
every other part opens it, even if it's running already. If someone touches a button while the app isn't running, your
program begins without a screen and gets `phone.hidden` and then `widget.touched`; `canvas.width` and `canvas.height` say
what the phone has. It ends after ten minutes if no music plays. If the app gets opened, it goes on with a screen, and
`phone.shown` says so. After the phone was restarted, it begins the same way and gets `widget.changed`, so that the
buttons work again. A program that has nothing to show then can use `phone.hide()`.

All widgets of an app show the same. `examples/beacon_board.peri` has a widget and takes what others share.

### Settings from before

When you rebuild a Java or Kotlin app in Perigree with the same id and key, it finds its old files with the `files` dock.
`phone.old_settings(name)` gives what the old app kept with `getSharedPreferences(name)`, as a `table of text to text`.
Truths are `"true"` or `"false"`, and sets have one item per line. Copy what you need, because the old settings stay as
they were.

`phone.last_end()` says why Android ended your app last time, for example `it didn't react anymore (6, ...)`, with
Android's own number and words, or `""` if it ended as it should. Android 11 and newer know that. It helps to find out
why an app closes by itself.

If the old app locked a file with a key in Android's `AndroidKeyStore`, `phone.old_secret(key, path)` unlocks it. `key` is
the key's alias, and the file must have the usual form for AES-GCM: one byte with the size of the start value (IV), that
value, and the rest. It gives an empty text if that doesn't work.

## Web pages in the app

`dock page` shows a web page inside an app, mostly so that people can sign in somewhere. It has the page's address
above it, so that they can see where they are. Your program never sees what they type.

| Page action | What it does |
|---|---|
| `page.open(address)` | shows a page; the address must begin with `https://` |
| `page.close()` | closes it |
| `page.cookies(address)` | gives what this site keeps in the app's browser, like `name=value; other=value` |
| `page.forget()` | deletes all of that, for every site |

`page.arrived(address: text)` says that a page has come, and `page.closed()` that it is gone. Cookies can be as good
as a password: keep them with `vault.keep`, and never send them to anyone else. On computers, `page.open` uses the
ordinary browser, and the rest does nothing.

## Sound effects

`dock fx` changes how the `music` dock sounds. What you set stays for all songs after it. Phones without one
of these effects leave it out; computers have them all.

| Fx action | What it does |
|---|---|
| `fx.bands()` | the middle of each band of the equalizer, in vibrations per second, as `list of whole`; often 5, or empty |
| `fx.band(n, decibels)` | makes a band louder or softer, usually up to 15.0 or -15.0; the first is 0 |
| `fx.bass(amount)`, `fx.wide(amount)` | more bass, or a wider sound for headphones, from 0.0 to 1.0 |
| `fx.louder(decibels)` | louder than normal, from 0.0 to 15.0; too much sounds harsh |
| `fx.room(n)` | an echo: 0 none, 1 to 3 rooms, 4 and 5 halls, 6 a metal plate |
| `fx.speed(times)`, `fx.pitch(times)` | faster or higher, from 0.25 to 4.0; not for radios |
| `fx.balance(lean)` | from -1.0, only left, to 1.0, only right |
| `fx.fade(seconds)` | when a song starts while another plays, one fades into the other; 0.0 for not |
| `fx.even(truth)` | evens out loudness: quiet songs come up and loud ones are held back; on phones from Android 9 on |
| `fx.off()` | takes back all of these |
| `fx.listen(truth)` | gets ready to measure what is heard. Android sees that as recording, so it asks the person |
| `fx.levels(count)` | how loud the low to high tones are right now, as that many `real` from 0.0 to 1.0, up to 256; empty while nothing plays or it isn't allowed |

To fade at the end of a song, start the next one when `music.length() - music.position()` gets
smaller than the time to fade.

To draw the sound, call `fx.listen(true)` once and `fx.levels` in each frame. It looks calmer if a bar falls slowly:
`set bar = max(level, bar * 0.85)`.

## Photos

`dock photos` shows the photos on a phone. It works in Android apps; on computers it's never
allowed and has nothing, so that the same program still runs there.

| Photos action | What it does |
|---|---|
| `photos.ask()` | asks to see the photos; the answer comes as `photos.allowed` |
| `photos.allowed()` | whether that is allowed, as `truth` |
| `photos.all()` | every photo, the newest first, as `list of whole`; empty if not allowed |
| `photos.name(photo)`, `album` | `text`, empty if unknown; first use `all()` |
| `photos.time(photo)` | when it was taken, in milliseconds since 1970; use `date_of` |
| `photos.small(photo)` | a picture for the canvas, about 256 dots wide, or 0; only the last 124 are kept |
| `photos.large(photo)` | the same, about as large as the screen; only the last 4 are kept |

The signal `photos.allowed(yes: truth)` needs the canvas dock too. On newer phones people can also
allow only some of their photos; then those are all there are. To let someone choose a single picture
without any permission, use `phone.pick` and `canvas.open`. `examples/photo_wall.peri` is a whole app.

## Videos

`dock videos` finds the videos on a phone and shows videos. It works in Android apps; on computers it's never
allowed and has nothing, so that the same program still runs there.

| Videos action | What it does |
|---|---|
| `videos.ask()` | asks to see the videos; the answer comes as `videos.allowed` |
| `videos.allowed()` | whether that is allowed, as `truth` |
| `videos.all()` | every video, the newest first, as `list of whole`. Until it's allowed only those that the app itself kept, from Android 10 on |
| `videos.name(video)`, `album`, `time` | as for photos |
| `videos.seconds(video)` | how long it is, as `real` |
| `videos.small(video)` | a picture from it for the canvas, or 0; kept together with the small photos |
| `videos.keep(path, name)` | copies a video file into a folder with the app's name inside Movies; from Android 10 on |
| `videos.watch(video)` | shows it on the whole screen, with buttons and gestures |
| `videos.open(path or address)` | the same for a file the app has, or an `https://` address of a video |
| `videos.title(title, below)` | what is written above the next video; `below` is smaller |
| `videos.colors(one, two)` | the colors of its buttons |
| `videos.subtitles(text)` | subtitles for the next video, as `.vtt` and `.srt` files have them, or `""` for none |
| `videos.begin_at(seconds)` | where the next videos begin; `0.0` for the beginning |
| `videos.neighbors(before, after)` | whether there are buttons for the video before and the next one |
| `videos.place()` | where the video is, in seconds as `real`, also right after it closed |
| `videos.playing()` | whether it plays |
| `videos.close()` | closes it |
| `videos.song(video)` | the number by which the music dock knows it, to only hear it: `music.play(videos.song(v))` |
| `videos.picture()` | the moving picture of the video that the music dock plays, for `canvas.picture`: ask again each time you draw. 0 until there is one, and if it's not a video |

`watch` and `open` pause the music. If a video is on the screen already, they show another one there. Call
`title`, `subtitles`, `begin_at` and `neighbors` before that. `videos.open` needs no permission.

A tap shows the buttons, two on the left or right go 10 seconds back or ahead, and two in the middle pause.
Moving a finger up or down changes the brightness on the left and the volume on the right. The screen turns the way
that the video is. When someone leaves with the home button, the video goes on in a small window.

`videos.allowed(yes: truth)`, `videos.closed()` and `videos.turned(way: whole)` are signals, and need the canvas dock
too. `turned` comes with `-1` or `1` when someone wants the video before or the next one, and with `1` when a video
ended and there is a next one: then call `watch` again. Without a next one it closes at its end.

## The camera and QR codes

`dock camera` shows what the camera sees, reads QR codes in it and takes photos. It works in Android apps; on computers it's never
allowed and has nothing, so that the same program still runs there. An ESP32-CAM has it too; see A camera board.

| Camera action | What it does |
|---|---|
| `camera.ask()` | asks to use the camera; the answer comes as `camera.allowed` |
| `camera.allowed()` | whether that is allowed, as `truth` |
| `camera.open(front)` | starts the one at the back, or with `true` the one at the front; gives whether that worked |
| `camera.picture()` | what it sees, for `canvas.picture`; 0 until there is something |
| `camera.snap(path)` | takes a photo in full size and saves it as a JPEG file |
| `camera.light(truth)` | turns the light next to it on or off, if there is one |
| `camera.close()` | stops it; do that when you don't need it, because it uses a lot of power |
| `camera.problem()` | why `camera.open` or a photo didn't work, or empty |

| Signal | When |
|---|---|
| `camera.allowed(yes: truth)` | after `camera.ask()` |
| `camera.saw(text: text)` | there is a QR code; again only if it was gone for 2 seconds |
| `camera.snapped(worked: truth)` | the photo is saved, or didn't work |

Ask for `camera.picture()` each time you draw, in a receiver of `canvas.frame`. While the app is out of
sight, the camera stops, and it starts again by itself. The picture is upright while the phone is.

`dock codes` works on every system, and needs no camera:

| Codes action | What it does |
|---|---|
| `codes.read(path)` | the text of a QR code in a PNG or JPEG picture; a problem if there is none |
| `codes.rows(text)` | makes a QR code: a list of rows, with `#` for each dark part and a space for each light one |

A code can hold up to 2331 bytes. Leave an edge of four light parts around it, or cameras won't find it.
Anyone can make a code, so show people an address before you open it. `examples/scanner.peri` does all of this.

## Nearby devices

`dock near` connects phones and computers on the same Wi-Fi, directly and without a server. One opens
a room, and up to 16 others join it with a code. It works between all systems.

| Near action | What it does |
|---|---|
| `near.code()` | gives a new code, like `K7QF-2MNX`, that can't be guessed |
| `near.host(name, code)` | opens a room; the name is what others see |
| `near.address()` | where the room is, like `192.168.1.5`, or empty if that is unknown |
| `near.search()` | looks for rooms of the same app for about 6 seconds |
| `near.join(address, name, code)` | joins a room; the name is your own |
| `near.visit(address, name, code)` | the same, but stays in the rooms that it is in already, up to 16, or fewer on a small chip. `near.heard` says which room spoke. Going to the same address again leaves that room first, for one that fell silent |
| `near.say(text)` | sends to everyone: for a guest that is the host, or all hosts, and for a host all guests |
| `near.tell(who, text)` | sends only to the one with this name |
| `near.leave()` | leaves, or closes the room |
| `near.show(who, path)` | shows a picture file to the one with this name, or to everyone with `""`; gives whether there is such a file and someone to get it |
| `near.picture(who)` | the last picture that this one showed, for `canvas.picture`; 0 until there is one |
| `near.keep(who, path)` | saves that picture as the file that it was; gives whether that worked |

| Signal | When |
|---|---|
| `near.found(name: text, address: text)` | there is a room; use the address with `near.join` |
| `near.joined(who: text)` | someone is connected; two with the same name become `Ann` and `Ann 2` |
| `near.heard(who: text, words: text)` | what someone sent |
| `near.showed(who: text, name: text)` | someone showed a picture. The name is the path it has there, or empty for what a camera sees |
| `near.left(who: text)` | someone left, or didn't answer for 35 seconds |
| `near.failed(problem: text)` | the code is wrong, the room is full or was closed, nobody is there, or there is no network. If the text is just `the code is wrong`, the other side said so |

- Guests only hear the host. If everyone should hear everything, let the host pass it on.
- One text can be up to 16 MB. For a file, send `files.part` after `files.part`, and put them together with `files.add_base64`.
  Let the other side ask for each one, so that they don't pile up. For songs, `music.copy` makes such a file.
- All of it is locked with the code, in the way the vault does. Others on the Wi-Fi only see the room's name.
  Pick codes with `near.code()`: a short one of your own could be found by trying. If someone learns the
  code later, they can also read what they recorded before.
- For devices that should always know each other, use `vault.key()` as the code and save it on both.
- The code is worked into a key, which takes a moment. Some Wi-Fi networks, mostly for guests, keep devices apart.
- Rooms are found by the app's name. If two programs with different names should find each other, let both call
  `near.family("my house")` with the same text before anything else of `near`.
- A picture that is shown can have up to 8 MB. With `""`, `near.picture` and `near.keep` take the first who showed something.
- A small chip can do all of this too, except for looking at pictures; see Small chips.
- A program without a canvas goes on until it has left.

## The vault

`dock vault` locks texts and files with a password.

| Vault action | What it does |
|---|---|
| `vault.lock(text, password)` | gives a text that nobody can read without the password |
| `vault.unlock(locked, password)` | gives the text back; fails if the password is wrong or anything was changed |
| `vault.lock_file(from, to, password)` | the same for a file of any size; gives its size |
| `vault.unlock_file(from, to, password)` | and back. It also opens files that the tool age locked with a password |
| `vault.new_password(path, old, new)` | another password for a file that `vault.lock_file` made |
| `vault.lock_age(from, to, password)` | makes a backup that the tool [age](https://age-encryption.org) opens as well: `age -d backup.age` |
| `vault.lock_twice(from, to, inner, outer)`, `vault.unlock_twice` | two locks with two passwords: ours inside and that of age outside |
| `vault.codes(password)` | gives three recovery codes as a `list of text`. Any two of them give the password back; one alone says nothing about it |
| `vault.recover(code, other)` | gives the password. Small letters, spaces and lines don't matter, and typing mistakes are noticed |
| `vault.key()` | gives a new password that can't be guessed, for programs rather than people |
| `vault.hash(text)`, `vault.hash_file(path)` | the SHA-256 of something, as 64 letters and digits: the same for the same bytes |
| `vault.keep(name, text)` | keeps a secret, such as a sign-in, and gives `truth`: did it work? |
| `vault.kept(name)`, `vault.drop(name)` | gives it, or an empty text; and deletes it |

`vault.keep` needs no password. On phones it locks the secret with a key in the phone's own safe place, which
never gives the key out: a copy of the file is worth nothing. On computers the key is in a file that only you can read, in
the folder `kept`. That helps against curious eyes, but not against other programs that you start.

The first time with a password takes up to a second or two on a phone, and 128 MB of memory, on purpose: it makes trying many
passwords slow and expensive. After that the program remembers it until it ends. Keys from `vault.key()` are quick at once.
There is no way back without the password or two codes for it.

Which lock for what:

- For every day, `vault.lock_file`. Its password can be changed. Copies from before the change still open with the old one
- For what has to open in ten years, `vault.lock_age`: many people use and check that format, and other programs can open it
- `vault.lock_twice` for the most important things. Whoever finds a mistake in one of the two still faces the other. Both passwords are needed
- `tools/open_vault.py` opens all of them with Python alone, without Perigree. Keep it next to your backups

The strongest lock doesn't help a weak password. Six or seven random words are good; `examples/strongbox.peri` suggests some. Keep recovery codes in
different places, and none of them next to the files.

A locked file begins with `perigree-vault/v2`, a line on how its key is locked with the password (scrypt with N = 2^17 and r = 8, then HKDF with SHA-256),
and a proof of that head (HMAC with SHA-256). The content follows in pieces of 64 KB, each with its number and a proof of its own (ChaCha20-Poly1305), as age
does it. `src/strong.peri` and `tools/open_vault.py` have the details. Recovery codes are Shamir's: points on a line for each byte. All of these methods are well known
and compared with other programs in our tests, but no expert has examined this code, so don't bet lives on it.

A password that is saved next to what it locks protects nothing. Let people type it.

## The web

| Web action | What it does |
|---|---|
| `web.get(name, address)` | asks for a page or data |
| `web.ask(name, method, address, headers, content)` | the same, with a method like `"POST"`, a `table of text to text` and a text to send |
| `web.save(name, address, path)` | puts what comes back into a file |
| `web.fetch(name, address, headers, path)` | the same, with a `table of text to text` to send along |
| `web.upload(name, address, headers, path)` | sends a file, with the method `"POST"` |
| `web.read(address)` | waits for the answer and gives it as `text`; can fail |

All but the last return at once. The answer comes later, as one of these signals, with the
name you gave. The program keeps running until every answer is there.

| Signal | When |
|---|---|
| `web.answered(name: text, answer: text)` | it worked; `answer` is empty after `web.save` and `web.fetch` |
| `web.failed(name: text, problem: text)` | there is no connection, or the site refused: `the site answered 404: ...` |

```
dock screen, web

body Weather {
  on answered(name: text, answer: text) {
    data = read_json(answer) else {
      return
    }
    screen.show("{name}: {json_number(data, "current.temperature_2m")} degrees")
  }
}

mission {
  weather = launch Weather
  link web.answered -> weather.answered
  web.get("Oslo", "https://api.open-meteo.com/v1/forecast?latitude=59.9&longitude=10.7&current=temperature_2m")
}
```

- Use `web.read` only in programs without a canvas, because nothing else happens while it waits.
- Up to 64 requests run at once. Answers can arrive in any order.
- Answers must be text. For pictures and other files, use `web.save`.
- Android can't use the method `"PATCH"`.
- On a computer, this runs the program `curl`. Windows 10 and later have it, and so do most Linux
  systems; if not, install it. Headers and content are never visible to other programs.
- Never put a password or key into a program that you give to others.

### The first answer wins

`dock race` gives a body `Race`. It waits for several things at once, takes the first answer, and doesn't wait longer than you say. It knows only names, so
anything that answers with a name can take part.

```
dock race, web, screen

mission {
  race = launch Race
  link web.answered -> race.answer
  link web.failed -> race.failed
  link race.lost -> screen.show
  send race.start(["one", "two"], 2.0)
  web.get("one", "https://one.example.com/")
  web.get("two", "https://two.example.com/")
}
```

| Send it | What it does |
|---|---|
| `start(names, seconds)` | waits for these, for so long at most. A new start forgets the one before it |
| `answer(name, words)` | one of them has answered. The first one wins |
| `failed(name, problem)` | one of them can't. The others still can |
| `give_up()` | ends it, and nothing more comes |

`won(name, words)` comes once at most, and otherwise `lost(why)`: when the time is up, or when all have failed. Answers after that are ignored, also those of
names that aren't in the race. For a second race, use new names, so that a late answer to the first can't win it. Example: `examples/race.peri`

## The harbor

With the `harbor` dock a program is a small web server: any browser can open its pages, and other programs can ask it things. It also
keeps lines open (WebSocket), on which both sides can say something at any time.

```
dock harbor, screen

body Site {
  on asked(visit: whole, method: text, path: text) {
    if path == "/" {
      name = harbor.safe(harbor.value(visit, "name"))
      harbor.answer(visit, 200, "text/html", "<h1>Hello {name}</h1>")
    } else {
      harbor.answer(visit, 404, "text/plain", "There is nothing here")
    }
  }
}

mission {
  site = launch Site
  link harbor.asked -> site.asked
  if harbor.open(8080, "home") {
    screen.show("Open http://localhost:8080/?name=Moon")
  }
}
```

| Action or signal | What it does |
|---|---|
| `harbor.open(port, who)` | opens it, and gives whether that worked. Who may come in: `"me"`, only this device, `"home"`, all in your network and in your Tailscale network, or `"everyone"` |
| `harbor.asked(visit: whole, method: text, path: text)` | someone asks for something. Answer now or later, with the number of the visit |
| `harbor.value(visit, name)` | a value from behind the `?` of the address or from a form, or `""` |
| `harbor.content(visit)`, `harbor.header(visit, name)` | what was sent along, and a part of its head, or `""` |
| `harbor.answer(visit, code, kind, content)` | the whole answer. The code is 200 if all is well, and the kind is like `"text/html"` or `"application/json"` |
| `harbor.begin(visit, code, kind)`, `harbor.more(visit, content)`, `harbor.finish(visit)` | an answer in pieces. Each piece goes out at once |
| `harbor.file(visit, path, kind)` | answers with a file of any size, and gives whether it can be read |
| `harbor.left(visit: whole)` | the visitor went away before the answer was done |
| `harbor.safe(text)` | the same words, but a page only shows them. Use it for all that came from others |
| `harbor.address()` | where others in your network find it, like `"192.168.1.20:8080"`, or `""` |
| `harbor.close()` | closes it. Lines that the program called stay |

For a line that stays open, a page asks with the method `"LINE"`. `harbor.accept(visit, name)` lets it in and gives it a name.
`harbor.call(name, "ws://192.168.1.20:3030/path")` calls another device, such as a printer. From then on both kinds are the same:

| Action or signal | What it does |
|---|---|
| `harbor.linked(name: text)` | the line is open |
| `harbor.tell(name, words)` | says something, and gives whether there is such a line |
| `harbor.heard(name: text, words: text)` | the other side said something |
| `harbor.hang_up(name)` | ends it |
| `harbor.cut(name: text, why: text)` | it ended, or it couldn't be reached |

- Up to 64 visitors and lines at once. What someone sends can have up to 16 MB, and a question has to be there within 30 seconds.
- With `"me"` and `"home"`, pages from elsewhere on the internet can't use your browser to reach in. They also can't press buttons here.
- Whoever is in your network can read what goes over these lines, because they aren't locked. So don't open it to `"everyone"` for
  anything that matters, and ask for a password only over a VPN such as Tailscale, which locks all by itself.
- It works on computers and Android, not on small chips yet. Lines can only go to a number like 192.168.1.20 and to `localhost`.

## The bridge

With `dock bridge` a program offers tools to an AI. A tool is an `on` of a body with a level, and a few words that tell the AI what
it is for:

```
dock bridge, screen

body House {
  lamp = 0

  tool look on state() "How bright the lamp is" {
    return "The lamp is at {lamp}"
  }

  tool free on dim(level: whole) "Dims the lamp, from 0 (off) to 100" {
    if level < 0 or level > 100 {
      fail "the level goes from 0 to 100"
    }
    set lamp = level
  }

  tool ask on unlock(why: text) "Unlocks the front door" every 60 {
    screen.show("The door is open: {why}")
  }
}

mission {
  house = launch House
  bridge = launch Bridge { name = "My house" }
  link bridge.called -> house.tools
  link bridge.did -> screen.show
}
```

| Level | What happens when the AI uses it |
|---|---|
| `look` | it runs. For tools that only tell something |
| `free` | it runs |
| `ask` | it waits until the owner says yes, each time. No answer within two minutes counts as a no |

- A `look` or `free` tool can't use `tools`, `portal`, or actions such as `files.remove` and `phone.install`, also not through functions of the program
  or signals to itself. If you are sure, write `tool free anyway`. What other bodies do with signals that the tool emits isn't checked. And whether a `look`
  tool really changes nothing is up to you.
- `every 60` lets it be used only once in 60 seconds.
- `return` gives the AI a `text`, `fail` a reason why it didn't work. Without either it hears "Done". A tool has to answer within a minute.
- Tools take text, numbers, truths, lists, tables by text, and shapes of those. Wrong or missing values don't get as far as the tool.
- The program can send the same signals itself, as with any `on`: `send house.dim(20)`.
- Each tool of a program needs its own name, also in different bodies.

`Bridge { name = "...", port = 8790, who = "home" }`: `who` is `"home"` for devices in the same network, or `"me"` for this one only. If the
program has web pages of its own, on the same harbor, add `alone = false`.

| Signal | When |
|---|---|
| `ready(ai: text, owner: text)` | the two addresses, once it is open |
| `wants(number: whole, what: text)` | a tool waits for a yes. Answer with `send bridge.allow(number)` or `send bridge.refuse(number)` |
| `did(what: text)` | something to show: the addresses, questions and results |

**The two addresses are keys.** The first is for the AI's app (MCP, over HTTP). The second is the owner's page, where you say yes or no. Never give
that one to an AI. Both stay the same, in `bridge-keys.json`; delete that file to get new ones. The way there isn't encrypted, so keep it in your own network.

- `bridge-rules.json` next to the program makes tools stricter without building it again: `{"dim": "ask", "unlock": "off"}`. It can never make one freer.
- Each use goes into `bridge.log`, refused ones too. Each line has the sum of the one before, and the vault keeps the last one.
  `check_bridge_log("bridge.log")` gives how many there are, or fails if a line was changed, taken out or cut off.
  This finds changes by others; it can't stop somebody who has the same rights as the program itself.

## Answers that keep their shape

A model writes piece by piece, and nothing forces it to write JSON that a program can read. A guide does: before each piece it rules out all that
wouldn't fit. So the answer always fits, whatever the model would rather say. Whether it is true is another matter.

```
dock forge, dice, screen

shape Light {
  room: text
  level: whole
}

mission {
  pieces = pieces_of(split("\{ \} [ ] \" : , 0 1 2 a e m o r l v", " "))
  guide = guide_of(schema_of(Light), pieces)
  answer = answer_begin(guide)
  room = 60
  while not answer.over {
    scores = field of f32 with length(pieces.ends)
    fits = answer_scores(guide, answer, scores, room)
    piece = forge.pick(fits, 1.0, 0, 1.0, dice.share())
    set answer = answer_add(guide, answer, piece)
    set room = room - 1
  }
  light = read Light from answer_text(answer)
  screen.show(light.level)
}
```

Here the scores are all 0, so the letters come by chance. A real program puts in what its model thinks of each piece, as `examples/small_mind.peri` does.

| Function | Gives |
|---|---|
| `schema_of(Shape)` | `text`: the JSON schema of a shape. Other AIs take it too, as `response_format` or `json_schema` |
| `calls_of(tools)` | a schema for using one of several tools: `{"name": ..., "arguments": {...}}`. It takes the list of tools as MCP writes it; can fail |
| `pieces_of(list of text)` | `Pieces`: what a model writes with. For pieces that are parts of letters, make one yourself: `Pieces { bytes = ..., ends = ... }`, with all bytes behind one another and a `list of whole` that says where each piece ends |
| `guide_of(schema, pieces)` | `Guide`; can fail. Make it once and use it for many answers |
| `answer_begin(guide)` | `Answer`: nothing yet |
| `answer_scores(guide, answer, scores, room)` | the scores, with a very low one for each piece that doesn't fit. `room` is how many pieces may still come, this one included: the answer ends in time. Can fail if that is too few |
| `answer_add(guide, answer, piece)` | `Answer` with that piece; can fail. Its `over` is `true` when it is complete |
| `answer_text(answer)` | what it says so far |
| `answer_needs(guide, answer)` | how many pieces it needs at most to end from here |

- A schema can have the types `object`, `array`, `string`, `integer`, `number`, `boolean` and `null`, and `properties`, `items`, `enum`, `const`, `anyOf`, `oneOf`, `minItems`,
  `maxItems`, `additionalProperties` and `$ref` inside the same schema. What can't be promised, such as `pattern` or `minimum`, is a problem from the start and not a surprise later.
  `format` only describes, as JSON Schema has it, so nothing checks it.
- All properties come, in their order, also those that aren't required. Whole numbers have at most 18 digits.
- Each byte that JSON needs has to be a piece of its own, as in all models that work with bytes. Pieces with nothing in them, such as the one for the end, never fit.
- It takes a fifth of a thousandth of a second for 8,000 pieces on a PC.

## Memory that can be searched

With `dock recall` a program keeps texts and finds them again, by their words, by their meaning, or both. All of it is locked by the vault.

```
dock recall, screen

body Look {
  on found(question: text, all: list of Memory) {
    for m in all {
      screen.show("{m.name}: {m.words}")
    }
  }
}

mission {
  look = launch Look
  memory = launch Recall
  link memory.found -> look.found
  link memory.trouble -> screen.show
  none = field of f32 with 0
  send memory.open("memory.vault", "six or seven random words")
  send memory.keep("lamp", "The lamp in the hall is a C3", none)
  send memory.find("where", "hall lamp", none, 5)
}
```

| Send it | What it does |
|---|---|
| `open(file, password)` | opens a memory, or begins a new one |
| `keep(name, words, vector)` | remembers something, at once and for good. What had this name before is forgotten |
| `drop(name)` | forgets it |
| `find(question, words, vector, most)` | looks for what fits best. `question` is only a name for this search |

| Signal | When |
|---|---|
| `ready(count: whole)` | it is open and has so many memories |
| `found(question: text, all: list of Memory)` | the best ones, the best first. A `Memory` has `name`, `words`, `score`, and `near`: 1.0 for the same meaning, 0.0 for nothing in common |
| `trouble(what: text)` | something went wrong. Always link this one |

- **A vector is what makes it find by meaning**: a `field of f32` that a model for that (an embedding model) makes of a text. All memories need the same model. `examples/recall.peri`
  gets them from llama-server. Without one, give an empty field; then only words count.
- With words and a vector it searches both ways, and joins the two lists by place (BM25 for words, the angle for meaning, and reciprocal rank fusion).
- Words are what stands between spaces and signs. Languages without spaces are found by meaning only.
- Each memory is a line of its own, locked and numbered. If somebody changes one, takes one out or changes their order, the memory doesn't open and says so. Lines cut
  off at the end can't be noticed. If the power goes in the middle of writing, only that last one is lost.
- It is all in the computer's own memory while it is open. 5,000 memories with 384 numbers each open in about 3 seconds. For passwords, see The vault.

## Running other programs

`tools.run(name, tool, values, input)` starts a program and returns at once. `values` is a
`list of text` with what goes after its name on a command line, and `input` is what it reads. When
it ends, `tools.done(name: text, result: whole, output: text)` arrives. `result` is 0 if all went well,
and -1 if it couldn't be started. `tools.end(name)` stops it.

While it runs, `tools.wrote(name: text, words: text)` brings what it writes, in pieces that aren't always whole lines.
Link that for tools that go on for long. Of one that writes a lot, `output` then only has the end.

```
dock screen, tools

body Log {
  on done(name: text, result: whole, output: text) {
    screen.show("{name}: {result}\n{output}")
  }
}

mission {
  log = launch Log
  link tools.done -> log.done
  tools.run("today", "date", ["+%Y"], "")
}
```

On a computer, the tool must be installed there. For an app, put programs for 64-bit ARM Linux in a
folder and add it with `--tools`. They must be able to run without other files, so link them statically.

A name with a `/` in it, like `"tools/perigree"`, is a file of the program's own, for example one that
`web.save` got. This also works in apps, for the same kind of programs. Only run what you trust: a tool
can do everything that your program can.

`tools.open(name, tool, values)` starts one that can be told more while it runs: `tools.say(name, line)` writes a line to
it. It ends by itself, or with `tools.end`. What comes back is as with `tools.run`.

A program made with Perigree gives a sign of life every second while it runs this way, as long as it gets around to what
arrives. `tools.silent(name)` says how many thousandths of a second ago the last one was, or -1 if there never was one, as
with programs that don't know this. So one that hangs can be told from one that has nothing to say. On Linux, all that a program
has started this way ends together with it, whatever the reason. On Windows and Android there are no signs of life yet.

### Doctor Moon

`examples/core.peri`, the Core, runs the programs of a Linux computer side by side, and starts one again when it crashes or hangs. One of them is
`examples/doctor_moon.peri`, the doctor of all the others: he repairs what gets damaged, from sealed copies. When he goes down, the rest goes on. They are
made of `runner.peri` and `doctor.peri` in `examples/parts`, which are short enough to read. Put the two into a folder with the programs, and a file
`wards.txt` with a line for each: its name, and then the files that it keeps things in, like `house_server house.txt`. Start `core`.

| What happens | What it does |
|---|---|
| a program crashes or ends | starts it again: at once, and later and later if it keeps falling, up to every 5 minutes |
| it hangs: 20 seconds without a sign of life | stops it and starts it again |
| its file is damaged, changed or gone | puts back a sealed copy, within 30 seconds, and starts that |
| it crashes 3 times soon after its start | gives it what it remembered before, and keeps the other as `.bad` |
| a copy is damaged | makes it again from the other one, within 10 minutes |
| Doctor Moon himself crashes, hangs or is damaged | the Core does the same for him. Until he is back, it starts the others without him |
| the Core hangs | after 20 seconds Doctor Moon wakes it. If that doesn't help, he ends it, and Linux starts it again |
| the Core's file is damaged | Doctor Moon puts it back |

A new version of a program goes into the folder `new`, under the same name. Doctor Moon tries it for 30 seconds, and goes back to the
one before if it crashes or hangs. All that happened is in `moon.log` and `core_keeps.log`,
step by step: what went wrong, what was looked at, what had to be done, and when the program was up again.
`tail -q -f moon.log core_keeps.log` shows both.

The copies are locked with a key, so a damaged or exchanged one is noticed. The key is on the same computer, though, so this
protects against accidents and not against someone who already runs programs as you.

Something has to start the Core with the computer, and again if it is ever stopped. On Linux that is systemd. With everything
in the folder `doctor-moon` in your home, save this as `~/.config/systemd/user/doctor-moon.service`:

```ini
[Unit]
Description=Doctor Moon
StartLimitIntervalSec=0

[Service]
WorkingDirectory=%h/doctor-moon
ExecStart=%h/doctor-moon/core
NotifyAccess=all
WatchdogSignal=SIGKILL
Restart=always
RestartSec=2

[Install]
WantedBy=default.target
```

The Core asks Linux to watch it. If it is silent for a minute, Linux starts all of them again.

Then `systemctl --user enable --now doctor-moon`, and once `loginctl enable-linger`, so that it runs without you signing in.

### The planetary shield

`examples/shield.peri` watches the home network from a Linux computer. For a day it learns what is normal, and then it warns about
what isn't. It never blocks anything.

| What it warns about | How it sees it |
|---|---|
| a device that was never here before | it asks all 254 addresses of the network every 2 minutes, and compares the numbers of their network cards |
| another router, or a device that answers as the router | the same |
| a program on this computer that now lets others connect | the list that Linux has |
| 5 or more wrong passwords for SSH in 2 minutes | the journal of the system, which you have to be allowed to read |

What it knows is in `shield.txt`, a line for each thing. It never forgives by itself: for something strange that is fine, write `known` in place of
`strange` in its line. Warnings are in `shield.log`, on the desktop, and in the Board viewer, where it is a board called Shield.
It needs `bash`, `ip`, `ss` and `sed`, which nearly every Linux has, and a home network of the usual size. Let Doctor Moon look
after it, with the line `shield shield.txt` in `wards.txt`.

A device can take another number for its network card, so this finds the careless and not everyone. What was already there on the
first day counts as normal, so read the list once.

## Portals

A portal runs another program, in any language, next to yours and behind a wall. You send it lines and it
sends lines back; nothing else gets through. If it crashes, your program goes on, and the portal can start it
again by itself. Use `tools` for a short job of your own, and a portal for what keeps running or what you
don't fully trust.

```
dock screen, portal

body Desk {
  on heard(name: text, line: text) {
    screen.show("{name} says {line}")
    portal.finish(name)
  }
  on ended(name: text, result: whole, why: text) {
    screen.show("{name} ended: {result} {why}")
  }
}

mission {
  desk = launch Desk
  link portal.heard -> desk.heard
  link portal.ended -> desk.ended
  portal.mend("calc", 3)
  portal.open("calc", "bc", [] of text)
  portal.say("calc", "6 * 7")
}
```

| Portal action | What it does |
|---|---|
| `portal.open(name, tool, values)` | starts a program, as in `tools.run`; one with this name that is open ends first |
| `portal.say(name, line)` | sends it a line |
| `portal.finish(name)` | says that no more lines will come, so that it can end by itself |
| `portal.close(name)` | ends it now, and everything it started, without a signal |
| `portal.running(name)` | gives `truth`: is it open, or waiting to be started again? |
| `portal.tool(tool)` | gives where a program is, with all folders, or an empty text if it isn't here |
| `portal.wall()` | gives what the wall holds back on this system, like `files, graphics, internet, memory, time` |

Rules for the wall count from the next `portal.open`:

| Portal action | What it does |
|---|---|
| `portal.internet(name, truth)` | lets it use the internet; at first it can't |
| `portal.graphics(name, truth)` | lets it use the graphics card; at first it can't. Only Linux holds it back |
| `portal.folder(name, path, change)` | lets it read this folder or file, and also change it if the last value is `true`; up to 8 |
| `portal.limit(name, megabytes, seconds)` | how much memory each of its processes may use, and how long it may calculate; 0 for no limit |
| `portal.setting(name, setting, value)` | gives it a setting (an environment variable), instead of the one it would get; up to 32 |
| `portal.mend(name, times)` | starts it again when it fails, up to this many times in a row |

| Signal | When |
|---|---|
| `portal.heard(name: text, line: text)` | it said a line |
| `portal.noted(name: text, line: text)` | it said a line as a problem or a note (stderr) |
| `portal.mended(name: text, times: whole)` | it failed and was started again; say again what it needs to know |
| `portal.ended(name: text, result: whole, why: text)` | it ended for good; `result` is 0 if all went well, and -1 if it couldn't start |

- It begins in a folder of its own, `portals/` and its name, inside your program's folder. That folder stays, so
  what it made is there afterwards. The name has letters from a to z, digits, `-` and `_`.
- It gets few of your settings (environment variables), because those can hold passwords.
- The first new start comes after half a second, and each one after that waits twice as long, up to half a minute. After
  a minute without trouble, the count begins again.
- Lines can be up to 16 MB. A program that doesn't read for so long that 32 MB are waiting counts as stuck, and
  ends. Bytes that aren't text become `?`.
- A line may stay inside a program that saves up what it says. Perigree programs send it when they ask
  for a line, and Python ones do at once.
- A program without a canvas goes on until its portals have ended.

What the wall can do depends on the system, so ask `portal.wall()` if it matters:

| | files | internet | memory, time |
|---|---|---|---|
| Linux 5.13 or later | yes | yes | yes |
| Android | no: it can reach your app's own files, but not those of other apps | yes | yes |
| Windows | **no** | **no** | yes |

On Linux it can still read what belongs to the system, such as `/usr` and `/etc`, and before Linux 6.12 it can stop
other programs of yours. With `portal.internet`, it can also reach your own network. With `portal.graphics`,
it gets what the driver offers for calculating and drawing, and it can read what the system says about its hardware. A driver is a large
program that runs with all rights, so allow that only to programs that need it. Set no limit for the memory of those with a card from NVIDIA,
because their driver takes far more addresses than memory. `examples/card_check.peri` tests it. Their driver also needs
a socket for itself, which it only gets without `portal.internet`, because with both a program could ask others on this computer to do things for it. No wall is perfect, so
don't run what you know to be harmful.

### Python and other large programs on phones

Programs that need files of their own, like Python, work in apps too. Put the program in the `--tools` folder and
a zip with its files in the `--with` folder. The first time, unpack that with `files.unpack` and `files.unzip`, and tell
the program where it is with `portal.setting`, usually as `PYTHONHOME` and `LD_LIBRARY_PATH`. They must have been
built for Android; ordinary Linux programs only work if they are linked statically.

`examples/uplink.peri` does this with Python, FFmpeg and yt-dlp, which `tools/uplink_tools.sh` gets. It is a whole
download app in 250 lines. Only download what you may, and keep to the rules of the site.

### Portals on other devices

With `dock near` as well, a joined device can use a portal, for example a phone that lets the PC do the work:

- `portal.offer(name)`, on the device that has it, lets joined devices use the portal with this name.
- `portal.reach(who, name)`, on the other one, connects to it. From then on `portal.say`, `portal.finish` and
  the signals work as if it were here. If it isn't offered or open there, `portal.ended` says so.

The other device can't choose the program, its values or its rules; it can only send lines. All who
reached a portal hear what it says. `portal.close` there only stops listening. What a line can make the
program do is up to that program, so don't offer one that runs any command it is sent.

## Small chips

`perigree build file.peri --for esp32-c3` makes a program for the ESP32-C3, a chip that costs a few dollars and sits on
boards such as the "SuperMini". Nothing else runs on it: no operating system and no library. `--for esp32` does the same for
the older ESP32, which has another processor and more pins; what is different there is under The ESP32 below. `--for uno` is
for an Arduino Uno, which is much smaller; see An Arduino Uno.

```
dock pins, clock

mission {
  while true {
    pins.turn(8, false)
    clock.wait(0.5)
    pins.turn(8, true)
    clock.wait(0.5)
  }
}
```

`perigree flash file.peri` looks which chip is there, builds the program for it, writes it to a board that is connected with a USB cable, starts it, and shows what it
says until you press Ctrl+C. It also takes a finished `.bin`. Add `--port /dev/ttyACM1` to any of these commands if there is more than one board.
`perigree board` says which board is connected: the chip and its revision, its memory, the size of its flash, its address, which
chip its USB goes through, what is on it now, and which pins to use. Nothing gets erased, and what was on the board goes on
afterwards. For an ESP32, `perigree board --closer` also looks for a camera, a memory card and more memory. That runs a small
program from the chip's memory, without touching the flash, and it uses the pins where an ESP32-CAM has these parts: 0, 2, 13 to 17, 26,
27 and 32. Take off what you connected to them before.
`perigree listen` only shows what the program says and sends what you type. All of these work on Linux. Elsewhere, write the `.bin`
at address 0 with another tool, or use Stellar Forge IDE on a phone. The program stays on the chip and starts whenever it gets power.

| Action | What it does |
|---|---|
| `pins.turn(pin, high)` | makes a pin high (3.3 volts) with `true`, or low (0 volts) with `false` |
| `pins.read(pin)` | gives `truth`: is this pin high? A pin that nothing is connected to is high, so a button goes between a pin and G (ground), and gives `false` while it is pressed |
| `pins.watch(pin)` | from now on, `pins.changed` arrives whenever this pin becomes high or low |
| `pins.glow(pin, share)` | makes a light at the pin shine with a share from `0.0` to `1.0`. The chip switches the pin 2000 times a second by itself. Up to six pins can do this at a time; `pins.turn` ends it |
| `pins.tone(pin, hertz)` | plays a sound on a passive buzzer, until `0.0` or `pins.turn`. Up to three pins can sound at a time, and they count among the six that glow |
| `pins.servo(pin, degrees)` | turns a servo like the SG90 to a place from `0.0` to `180.0`, and holds it there until `pins.turn`. Servos count among the six that glow, and beside them only two pins can sound. **Its red wire needs 5 volts, better from a supply of its own whose ground is joined to the board's** |
| `pins.volts(pin)` | measures how many volts are at a pin, from 0 to about 2.5. Only pins 0 to 4 can do that |
| `pins.pulse(pin, high, seconds)` | waits for the next time the pin is high (or low, with `false`), and gives how many seconds that lasted. `0.0` if it wasn't over soon enough |
| `pins.heat()` | how warm the chip itself is, in degrees Celsius. That is some degrees more than the air around it |

The pins to use are 0 to 10, 20 and 21. The blue light on a SuperMini is at pin 8 and shines while that is low. Its BOOT
button is at pin 9. **A pin gives very little current, and more than 3.3 volts destroys the chip.** Never connect mains
power, or a motor without a part made for that.

A pin that is watched sends `pins.changed(pin: whole, high: truth)`:

```
dock pins, screen

body Door {
  on changed(pin: whole, high: truth) {
    if high {
      screen.show("Open")
    } else {
      screen.show("Closed")
    }
  }
}

mission {
  door = launch Door
  link pins.changed -> door.changed
  pins.watch(3)
}
```

The mission has to end first, as with everything that arrives. Buttons shake a little when they are pressed; a pin that
has changed is left alone for 20 thousandths of a second, so that one press doesn't count twice. While the program
waits in `clock.wait` or works, nothing arrives, and a press that is over by then is missed.

### Talking with an app

A chip and a program on a phone or a Linux computer can send each other texts over the USB cable. Both use the `cable`
dock, in the same way:

| Action or signal | What it does |
|---|---|
| `cable.open()` | begins. An app looks for a board until there is one, also after it was unplugged |
| `cable.tell(words)` | sends a text. Without anyone at the other end it is lost |
| `cable.close()` | ends it |
| `cable.joined()` | a program at the other end answers. It comes again when that program starts anew |
| `cable.heard(words: text)` | a text has come |
| `cable.left()` | the other end is gone. A chip notices that after about 3 seconds |
| `cable.said(line: text)` | only in apps: a line that the chip shows with `screen.show`, or that it says when it starts |
| `cable.failed(why: text)` | only in apps: why it can't use the board, for example because another app does. It goes on trying |

```
dock cable, pins

body Light {
  on heard(words: text) {
    pins.turn(8, words != "on")
  }
}

mission {
  light = launch Light
  link cable.heard -> light.heard
  cable.open()
}
```

A chip takes texts of up to 2000 bytes. It reads them while its signals wait, so not during `clock.wait`. What someone
types in `perigree listen` or in Stellar Forge arrives as `cable.heard` too. On a chip, don't use `keyboard.ask` and
`cable` together, because both read the same line. An app with the setting `PERIGREE_BOARD=/dev/ttyUSB0` in its
environment uses that port instead of looking for one. On Windows, `cable` only says that it can't work there yet.

### The ESP32

Boards with an ESP32, such as those with an ESP32-WROOM, ESP-32S or ESP-32U, and the ESP32-CAM, run the same programs with
other pins:

- The pins to use are 0, 2, 4, 5, 12 to 19, 21 to 23, 25 to 27 and 32 to 39. Pins 34 to 39 can only be read, and nothing pulls
  them up: a button there needs a resistor of its own. Pins 1 and 3 are for the cable, and 6 to 11 for the chip's own memory.
- Many boards have a light at pin 2, which shines while that is high. The ESP32-CAM has a red one at pin 33, which shines
  while that is low, and a very bright one at pin 4. The BOOT button, or IO0, is at pin 0.
- Leave pin 12 alone while the board starts. If something pulls it high then, the chip can't read its own memory.
- `pins.volts` works at pins 32 to 39, from about 0.15 to 3.1 volts.
- There is no `pins.heat`. `wifi` and `near` work as on the ESP32-C3.
- The ESP32-CAM's slot for a memory card is `files.card(13, 14, 15, 2)`. A card that was in use holds pin 2 high until its
  power goes away, and then the chip can't take a new program: take the card out, or pull the cable for a moment.
- USB goes through a chip beside it, a CP210x, CH340 or CH9102. It can't tell whether anyone listens, so what the program
  says while nobody does is lost.
- `pins.beside()` gives what is beside the chip on its board, as text with a line for each: `memory 8` for more memory in MB,
  `camera OV2640`, and `card 30436` for a memory card in MB. It is `""` if nothing answers. It isn't for programs with Wi-Fi
  or the `camera` dock.
- It runs at 40 MHz, and at 240 with Wi-Fi.
- With Wi-Fi or the camera a program can have 256 KB of code, and 111 KB of memory next to its stack. The radio needs more power at times,
  so a board that starts again and again then needs another cable or plug.

### Boards for an AI app

`perigree connector` lets an AI app use the boards at a computer with Linux. It speaks MCP, an open standard that many AI apps know,
as "streamable HTTP". The app can look at a board, run a program on it, read what the program says and send it a line, and read this
guide. It can't see files, start other programs or use anything else on the computer, and programs that it sends can't `use` files.

1. Install Tailscale on the computer, and allow yourself to use it once: `sudo tailscale up`, then
   `sudo tailscale set --operator=$USER`.
2. Plug a board in and run `perigree connector`. The first time, Tailscale shows a page where you allow a public address (Funnel).
3. Give your AI app the address that appears, as a custom connector or MCP server without a sign-in.

The address has a key in it, so whoever has it can use your boards: treat it like a password. The key stays the same next time;
`--new-key` makes a new one and locks out the old. An app that can send a key by itself can use `https://…/mcp` with
`Authorization: Bearer` and the key instead. Everything that is done shows in the terminal. It ends after 2 hours, or `--hours <n>`,
or with Ctrl+C, and the public address with it. With a tunnel of your own, add `--no-tunnel` and let it lead to `127.0.0.1:8787`;
`--at <number>` takes another number.

A phone can lend the board at its cable: **Which board?** in Stellar Forge, then **Let an AI app use it**, with the address and the
code that the connector shows. That goes over the Tailscale network only, so both need Tailscale. A computer lends with
`perigree lend <address> <code>`.

### An Arduino Uno

`--for uno` makes programs for an Arduino Uno and boards built like it, whose chip is an ATmega328P. It has 2 KB of memory and
room for a program of 31 KB, so an Uno does less than the others: the docks are `pins`, `sensors`, `display`, `clock`, `dice` and
`screen`, and there are no tables and no orbits. Everything else of the language works, also bodies, signals, lists, texts and reals.

- Pins 2 to 13 have the numbers that are printed on the board, and A0 to A5 are 14 to 19. Pins 0 and 1 are the cable.
- The light marked L is at pin 13, and shines while that is high. A button goes between a pin and GND, and reads as low while
  it is pressed; nothing else is needed.
- `pins.glow` works at pins 3, 5, 6, 9, 10 and 11, `pins.volts` at 14 to 19 for 0 to 5 volts, and all others at any pin.
- One pin can sound at a time, and meanwhile 3 and 11 can't glow. Up to 6 servos can move, and then 9 and 10 can't glow.
- `sensors` has all but `loud` and `claps`, whose microphone needs a faster chip. Most parts of a sensor kit want 5V, and Echo of
  an HC-SR04 goes straight to a pin here, without resistors.
- `display` works with the same screens of 128 x 64 dots. Give those 3.3V, unless their paper says that 5 is fine. What is drawn
  takes 1 KB, half of the memory, so keep lists and texts short beside it. Small letters take 1.3 KB of the program's room, and
  larger ones 4.8 KB more; if the size is a plain number, only those that are used come along. All parts with SDA and SCL can
  share two pins, like A4 and A5, which are 18 and 19. A DS3231 beside the screen gets 3.3V too, because it pulls both wires up to
  what it gets.
- `pins.heat` is missing. `clock.now` counts in milliseconds from the start, and time is measured in steps of 4 microseconds.
- The pins work with 5 volts. That is too much for the pins of an ESP32 or of parts made for 3.3 volts.

Whole numbers and reals give the same answers as everywhere, with all their 64 bits. The chip works with 8 bits at a time, so
Perigree looks how large each whole number can ever get, and uses fewer bytes for those that stay small. A loop from 1 to 100
is therefore much quicker than a number that keeps growing. Adding two reals takes about 35 microseconds, and `sin` 2.5
milliseconds. Reading a text with more than 15 digits as a real can give another last digit than on a computer.

The finished program is a `.hex` file, which other tools for an Uno can write too. `perigree flash` does that itself, with the
small loader that every Uno has. That one starts a new program whenever the board restarts, also when someone opens its port.

### A camera board

On an ESP32-CAM, the `camera` dock takes pictures, which are JPEG files from the start:

| Action or signal | What it does |
|---|---|
| `camera.open(false)` | starts the camera; gives whether that worked. `camera.problem()` says why not |
| `camera.show(who)` | sends what it sees right now to the one with this name in the `near` room, or to everyone with `""` |
| `camera.snap(path)` | saves a photo, on a memory card. `camera.snapped(worked: truth)` follows |
| `camera.wide(dots)` | how wide its pictures are at most: 320, 640, 800, 1024, 1280 or 1600. It begins with 640 |
| `camera.flip(truth)` | turns them around, if the board hangs upside down |
| `camera.mirror(truth)` | swaps left and right |
| `camera.tune(name, level)` | changes how it makes its pictures, after `camera.open`; see below |
| `camera.dark()` | whether it's so dark that `auto` had to turn `night` on. It finds that out from the pictures it makes for someone, which takes about 10 seconds |
| `camera.wire(name, pin)` | another pin for a wire of a camera that you connect yourself, before `camera.open`; see below |
| `camera.light(truth)` | the very bright light at pin 4. It gets hot; `pins.glow(4, 0.2)` is often enough |
| `camera.close()` | stops it, which keeps the board cool |

```
dock wifi, near, camera

body Eye {
  on ready(address: text) {
    near.host("Camera", "K7QF-2MNX")
  }

  on heard(who: text, words: text) {
    camera.show(who)
  }
}

mission {
  eye = launch Eye
  link wifi.joined -> eye.ready
  link near.heard -> eye.heard
  camera.open(false)
  wifi.join("my Wi-Fi", "its password")
}
```

The camera sees to the light by itself, but it takes all of its picture together. With a bright window in it, the room around gets
dark. `camera.tune("auto", 1)` helps with that: Perigree looks at a picture every two seconds or so, leaves out what glares, and makes
the rest neither too dark nor too bright. The window may then be white. These can be tuned:

| Name | Level |
|---|---|
| `auto` | 1 or 0: see to the light as above. It begins with 0 |
| `exposure` | from -2 for darker to 2 for brighter. It ends `auto` |
| `night` | 1 or 0: get more out of little light, which makes pictures grainy. It ends `auto` |
| `brightness`, `contrast`, `color` | from -2 to 2 |

The next `camera.open` begins with ordinary pictures again. An OV7670 keeps its own ways.

On the other side `near.showed` arrives, and `near.picture(who)` is the picture. If that asks for the next one each time, it's
live. Asking twice at the start is faster: then the next picture is always on its way while the last one arrives. `examples/camera_board.peri` and `examples/camera_view.peri` do all of this, with photos on the memory card too.

- It takes a moment until the first picture, because the camera first finds out how bright it is.
- The camera needs pins 0, 5, 18, 19, 21 to 23, 25 to 27, 32, 34 to 36 and 39. The BOOT button is at one of them, so a program
  can't use that. 13, 14, 15 and 2 are for the memory card, and 4 for the light.
- Without the memory of 4 MB that most of these boards have beside the chip, pictures are 320 dots wide.
- While `camera.snap` saves a large photo, nothing else happens for up to a few seconds.
- It knows the cameras OV2640, OV3660, OV5640 and OV7670. Others don't work yet.

An OV7670 can be wired to any board with an ESP32, not an ESP32-C3. It gets 3.3 volts, never 5, and short wires, 10 cm if possible:

| OV7670 | Board | OV7670 | Board |
|---|---|---|---|
| 3V3, RESET | 3.3 | D0 | 5 |
| GND, PWDN | GND | D1 | 18 |
| SIOD (SDA) | 26 | D2 | 19 |
| SIOC (SCL) | 27 | D3 | 21 |
| VSYNC | 25 | D4 | 36 (VP) |
| HREF | 23 | D5 | 39 (VN) |
| PCLK | 22 | D6 | 34 |
| XCLK | 0, or 33 if the board has no pin 0 | D7 | 35 |

For other pins, say so before `camera.open`, with the names that are printed beside the camera's pins, for only the wires that
differ: `camera.wire("D0", 13)`. The names are `D0` to `D7`, `VSYNC`, `HREF`, `PCLK`, `XCLK`, `SIOD`, `SIOC`, `PWDN` and `RESET`, or
what some makers print, like `VS`, `HS`, `SDA`, `SCL` and `Y2` to `Y9`. Pins 34 to 39 can only listen, so they suit `D0` to `D7`, `VSYNC`, `HREF` and
`PCLK`. `PWDN` and `RESET` can go without a pin, as -1.

The same programs work with it. Its pictures are always 320 dots wide, because the board has little memory, and `camera.wide` does
nothing. It makes no JPEG files, so the chip does, from every eight rows as they arrive. That comes to 12 pictures in a second
at most, and fewer if the chip can't keep up. `perigree board --closer` says whether it answers.
- The camera is run by a part from Espressif, like the radio.

### Wi-Fi

`dock wifi` lets the chip join a Wi-Fi. After that the `near` dock works as on phones and computers, so a chip can open a room
that an app finds, or join one.

| Action or signal | What it does |
|---|---|
| `wifi.join(name, password)` | begins, with an empty password for an open Wi-Fi. It goes on trying until it works, and also when the Wi-Fi was lost |
| `wifi.host(name, password)` | opens a Wi-Fi of the chip's own, with a password of 8 to 63 letters. Up to 10 devices can join it. It works alone or beside `wifi.join`. Two empty texts close it. Only on an ESP32, and not beside a camera |
| `wifi.guests()` | how many devices are in it |
| `wifi.leave()` | ends both |
| `wifi.address()` | the chip's address, like `192.168.1.23`, or empty |
| `wifi.updates(name, code)` | from now on, whoever knows the code can put a new program on the board over the Wi-Fi; see below |
| `wifi.update(path)` | takes a new program from the memory card; can fail. If it worked, the board starts it 1.5 seconds later |
| `wifi.tries()` | how many tries it took to get into the Wi-Fi, or how many there were so far |
| `wifi.trouble()` | why the last tries failed, up to four, the newest first, with Espressif's number for each; empty if none did |
| `wifi.strength()` | how strong the Wi-Fi is: about -40 is very good, and -80 is weak |
| `wifi.joined(address: text)` | it is connected and has an address |
| `wifi.opened(address: text)` | the chip's own Wi-Fi is open, and this is the chip's address in it, `10.77.77.1` |
| `wifi.left()` | the Wi-Fi is gone. It is already looking for it again |
| `wifi.failed(why: text)` | the name or the password is wrong, or something else. If there is no Wi-Fi with this name, it lists up to eight that the chip does see. It goes on trying |

```
dock wifi, near, pins

body Light {
  on ready(address: text) {
    near.host("Lamp", "K7QF-2MNX")
  }

  on heard(who: text, words: text) {
    pins.turn(8, words != "on")
  }
}

mission {
  light = launch Light
  link wifi.joined -> light.ready
  link near.heard -> light.heard
  near.family("my house")
  wifi.join("my Wi-Fi", "its password")
}
```

- The chip only knows Wi-Fi with 2.4 GHz, and WPA2 or newer. If a router gives 2.4 and 5 GHz the same name, that works.
- Begin with `near` in `wifi.joined` or `wifi.opened`, and not before.
- A chip that is in two Wi-Fis hears both, so a room that it opens is there for both. But those in one don't reach those in the
  other through it, and its own Wi-Fi gives no way to the internet.
- Both Wi-Fis are on the same channel. While the chip looks for the other one its own is silent for a few seconds, so it only
  looks once a minute as long as someone is in its own.
- One text can have up to 8000 bytes on a chip. A room on a chip has space for about 8 guests.
- **Whoever holds the chip can read the password out of it.** A Wi-Fi for guests is a good place for such devices, if it doesn't
  keep them apart.
- After a problem that ends the program, a chip with Wi-Fi starts again after 10 seconds.
- `examples/house_hub.peri`, `house_part.peri`, `house_server.peri` and `house.peri` show how many devices work as one, and go on when some
  of them drop out.
- Only `near` uses the Wi-Fi so far. `web` isn't there yet.
- On an ESP32-C3, pins 0 to 4 can measure volts while the radio is on, but less steadily.

The radio needs about 640 KB of the chip's flash, so the first time `perigree flash` takes longer. This part runs before the
program and beside it. It is the work of Espressif and others, and only its source outside of the radio itself is open; see
`radio` and `licenses/radio.txt`. The program itself stays all Perigree.


### When a program hangs

An ESP32 or ESP32-C3 has a small clock of its own that restarts it unless the program gives a sign of life. Perigree does that
by itself, so there is nothing to switch on. If a program does nothing but calculate for 30 seconds, it is going round in
circles, or a part of the chip never answered. Then the board starts again and shows why.

Waiting is not hanging. `clock.wait`, `clock.now`, `pins.read`, `keyboard.ask`, showing something, and waiting for signals all
count as a sign of life. If something really has to calculate for longer, put `clock.wait(0.0)` in between.

`clock.frozen()` gives how often that happened since the board got power; on other systems it is always 0. `examples/guard.peri`
hangs on purpose when BOOT is pressed.

`clock.cause()` says why the board started this time:

| | |
|---|---|
| `power` | it got power, or its reset button was pressed |
| `freeze` | the program hung, and the guard started it again |
| `crash` | the program stopped with a problem, or the part for Wi-Fi did. It goes on with what that was, like `crash: this chip has run out of memory` |
| `low power` | the power went too low for a moment |
| `cable` | a computer or phone at the USB cable did it, for example for an upload |
| `program` | the program did it itself, like after an update over the Wi-Fi |
| `sleep`, `other` | it woke up, or something else |

On other systems it is always `start`. Some power dips look like `power`.

`clock.memory()` gives how many bytes of the board's memory the program can still use. A board has little, and stops with a problem
when nothing is left. Each phone or computer that is connected over the `near` dock needs up to 10 KB while much goes back and
forth, and next to nothing while it is quiet. A new one is only let in while at least 10 KB are left; until then it hears that the room is full.

After an update over the Wi-Fi each of these restarts counts, so a new program that hangs three times before it could be
reached makes room for the one before; see the next part. What this can't notice: a program that keeps looking at the clock or a pin but
does the wrong thing, and a radio that went silent while the program goes on. An Uno doesn't have this guard.

### New programs without a cable

```
dock wifi, screen

mission {
  wifi.updates("Bed light", "MOON-1234")
  wifi.join("my Wi-Fi", "its password")
}
```

This is all that a board needs. Run in Stellar Forge IDE shows it then, and `examples/update_boards.peri` does the same on a
computer. The code protects it, so make one of your own with `near.code()`; what is sent is locked with it.

The flash has two halves for programs with Wi-Fi. A new one goes to the half that isn't running, gets checked there, and
only then the board starts it. The one before stays, and the board goes back to it by itself in these cases:

- the new one stops with a problem or hangs three times in a row,
- or it didn't get as far as `wifi.updates` with a Wi-Fi within 4 minutes. So a program without that line doesn't stay.

If the power goes away in the middle, nothing happened. A program for another kind of chip is refused.

From a memory card, `wifi.update("update.bin")` takes a file that `perigree build` made or that the Forge saved. Remove the file after
that, or it happens again with every start. Files that a program keeps in the flash stay as they are.

On the other side, `near.family("Perigree boards")` and `near.search()` find the boards. After `near.join` a board says
`board esp32 3`: what programs for it are built for, and a number that grows with each new program and goes back with an old
one. `near.update(who, path)` sends a program; it gives `false` if the file isn't one with Wi-Fi. Then the board says `at 32768` and
so on, and at the end `done`, or `no` and why not.

Whoever joined like that can also watch the board: after `near.tell(who, "watch")` it sends what its program shows with
`screen.show`, beginning with the last 20 lines, as `log 4711 12 3 It is warm`. That is a number which differs with each start, the
number of the line, how many seconds ago it was, and the line, in pieces of up to 120 letters. Every 3 seconds comes `tick`. The Board
viewer and Live output in the Forge do this, so with `wifi.updates` they can show any board.

It answers three more words. After `about` it looks at both halves of its flash, which takes a few seconds, and says for example
`about 4 664848 477766163 whole hurt 812 80608`: its number, how large its program is, the sum of that, whether the sum is right (`whole` or `hurt`, or
`old` for a program from before v0.62.5), the same for the other half or `none`, for how many seconds it has run, and how much memory is left. After
`copy` it sends its program like a picture with the name `program`: then `near.showed` comes, and `near.keep` saves it. In front of what `near.update`
sends belong 64 KB that can be anything. After `restart` it starts again.

**A copy contains the password of your Wi-Fi**, as the program itself does. So whoever knows the code can get at it. That was so before, since he could put a
program of his own on the board, but don't give the code away, and lock such copies. `examples/drones.peri` does, and looks after boards this way.

Three can be there at once. If someone else comes, those who don't show the right code make room first, then one that
has been silent for 5 seconds, and then one that only watches. On its cable a board says when it turned someone away.

### Sensors and other parts

The `sensors` dock knows parts that speak in a way of their own. Most of these can fail, because a wire can come loose.

| Action | What it does |
|---|---|
| `sensors.air_heat(pin)`, `sensors.air_damp(pin)` | degrees Celsius and percent from a DHT11 or DHT22; can fail. They measure every 2 seconds at most, so asking more often gives the same again |
| `sensors.probe_heat(pin)` | degrees Celsius from a DS18B20, which takes 0.75 seconds; can fail. One per pin |
| `sensors.distance(ping, echo)` | centimeters from an HC-SR04, up to about 4 meters; can fail. **Its Echo pin gives 5 volts: put 1 kilo-ohm between it and the pin, and 2 kilo-ohms between the pin and ground** |
| `sensors.motion(data, beat)` | six numbers from an MPU6050: the pull in three directions in g, and how fast it turns around them in degrees a second; can fail. `data` is SDA, `beat` is SCL |
| `sensors.time(data, beat, rest)` | the time from a clock with a battery, as `"2026-12-23 11:04:05"`; can fail. For a DS1302 the pins are DAT, CLK and RST. For a DS3231 or DS1307 they are SDA and SCL, with `-1` for `rest` |
| `sensors.set_time(data, beat, rest, time)` | sets it, from a text like that; can fail |
| `sensors.remote(pin)` | listens to a remote control with an infrared receiver. Then `sensors.pressed(button: whole, again: truth)` says which button; `again` is true while it is held. It knows the NEC way, which most small remotes use |
| `sensors.dial(a, b)` | watches a rotary encoder, up to four of them. Then `sensors.turned(pin: whole, way: whole)` gives `a`, and `1` or `-1` for each step |
| `sensors.loud(beat, side, data)` | how loud it was since the program last asked, in decibels, but at most in the last 60 milliseconds unless it also counts claps; can fail. For an INMP441, whose pins are SCK, WS and SD. **VDD goes to 3.3 volts, and both GND and L/R to ground** |
| `sensors.claps(beat, side, data)` | listens for claps with the same microphone, one per chip. Then `sensors.clapped(times: whole)` says how many there were, half a second after the last one. What stays loud, like music, doesn't count, and what is too low or too high for a clap, like a knock or a click, seldom does. If such noises are mixed in, it says nothing. More than nine don't count either |

What a microphone hears stays on the chip; a program gets the loudness and the claps, not the sound. On the older ESP32 such a program goes
on top of the part for Wi-Fi, also without Wi-Fi, because that part starts the fast clock that the microphone needs.

### Stepper motors

The `motors` dock turns up to six stepper motors on an ESP32-C3 or an ESP32. An Uno doesn't have it.

```
dock motors, screen

mission {
  left = motors.driver(5, 6)
  up = motors.driver(7, 10)
  motors.speed(left, 2000, 8000)
  motors.speed(up, 2000, 8000)
  motors.guard(20, false)
  motors.home(left, 3, false, -20000)
  motors.home(up, 4, false, -20000)
  motors.plan(left, 1600)
  motors.plan(up, 400)
  motors.go() else problem {
    screen.show("{problem}, at {motors.place(left)}")
  }
}
```

| Action | What it does |
|---|---|
| `motors.driver(step, direction)` | gives the number of a motor behind a driver board that takes steps, such as an A4988, DRV8825, TMC2209 or TB6600. The pins are STEP and DIR (or PUL and DIR) |
| `motors.coils(a, b, c, d)` | gives the number of a small motor like the 28BYJ-48 behind a ULN2003 board, whose pins are IN1 to IN4. One turn of that motor is 4076 steps |
| `motors.speed(motor, fastest, gain)` | at most this many steps a second, up to 20000, and how many more each second it may do. Without this it is 500 and 1000 |
| `motors.move(motor, steps)` | turns it that far, the other way if that is less than 0; can fail |
| `motors.plan(motor, steps)`, `motors.go()` | several motors together: they start and arrive at the same time, in a straight line. `go` can fail |
| `motors.home(motor, pin, pressed, steps)` | looks for the switch at the end: at most this many steps that way, at a quarter of the speed, then slowly off it again. There the motor's place is 0. `pressed` is how the pin reads when the switch is pressed; can fail |
| `motors.guard(pin, normal)` | a switch that stops all motors at once, without slowing down first, when the pin isn't `normal` any more. The move fails, and so does each one after it until the switch is well again |
| `motors.ignore(pin)` | takes no notice of that switch any more, for example to drive away from it |
| `motors.place(motor)` | how many steps it is away from where it started, or from the switch |
| `motors.rest(motor)` | switches the coils of a motor from `motors.coils` off, so that it doesn't get warm. A driver board has a pin for that, often called EN: use `pins.turn` |

- **For a switch that stops, use one that is closed while all is well,** between the pin and G, with `motors.guard(pin, false)`. Then a broken wire stops the motors too.
  Pins 34 to 39 of an ESP32 need a resistor of 10 kilo-ohms to 3.3 volts for that.
- The program waits while motors turn. Nothing arrives meanwhile, also not over the Wi-Fi: **a stop button of an app isn't a stop button.** A machine that can
  hurt someone needs a switch that takes its power away, without any program in between.
- A motor that can't keep up loses steps, and nobody notices: `motors.place` counts the steps that were asked for.
- Each line starts and ends standing still. Curves out of many short lines work, but slowly. For a 3D printer or a milling machine, a board with
  firmware made for that is better, and a program can talk to it.
- With a driver board that splits steps, 200 steps for a turn become 3200 at 16 parts. Set the current of the board before the first
  move, and never connect or disconnect a motor while the board has power.

### Colored lights

The `lights` dock tells colored lights that each have a chip of their own (WS2812B, also called NeoPixel) what to do, on an ESP32-C3 or an ESP32. They hang behind one
another on a single wire. An Uno doesn't have it.

```
dock lights

mission {
  chain = lights.chain(4, 8)
  lights.fill(chain, 40, 0, 10)
  lights.color(chain, 0, 0, 0, 255)
  lights.show(chain)
}
```

| Action | What it does |
|---|---|
| `lights.chain(pin, count)` | gives the number of a chain of 1 to 300 lights at this pin. There can be 8 chains |
| `lights.color(chain, place, red, green, blue)` | gives a light a color, each part from 0 to 255. The first light is at place 0, and places that aren't there are left out |
| `lights.wheel(chain, place, degrees, bright)` | a color of the rainbow: 0.0 is red, 120.0 green and 240.0 blue. `bright` is from 0.0 to 1.0 |
| `lights.fill(chain, red, green, blue)` | gives all of them a color |
| `lights.fade(chain, share)` | makes all of them darker, to this share. Again and again, it draws tails |
| `lights.dim(chain, share)` | how bright the whole chain gets, whatever its colors: `0.25` until you say something else |
| `lights.show(chain)` | sends it all. Until then nothing changes |

- **Wiring:** 5 volts, GND, and the pin to DIN of the first light. Its DOUT goes to DIN of the next one. Single lights without a strip also want a capacitor of 0.1 microfarads
  each, between 5 volts and GND.
- **Power:** each light takes up to 60 milliamperes when it is white and at its brightest. A board on USB can feed about 8 to 10 dimmed ones. For more, use a supply with 5 volts and
  join its GND to that of the board.
- These lights would like 5 volts on DIN too, and a pin gives 3.3. That mostly works with a short wire. If they flicker or show wrong colors, put a 74AHCT125 in between.
- Showing takes 30 millionths of a second for each light, and nothing else happens meanwhile.

### A small screen

`dock display` draws on a screen of 128 x 64 dots with the four pins VCC, GND, SCL and SDA, 0.96 or 1.3 inches large. It gets **3.3 volts**.

```
dock display

mission {
  display.open(21, 22)
  display.write("21.5 °C", 0, 0, 2, true)
  display.show()
}
```

| Action | What it does |
|---|---|
| `display.open(data, beat)` | begins, with the pins of SDA and SCL; can fail, if no screen answers |
| `display.show()` | shows what was drawn since. Only what is different gets sent, so it can be often |
| `display.clear()` | makes the drawing black |
| `display.write(text, x, y, size, lit)` | letters, with `x` and `y` for the upper left corner. Size 1 has 6 x 9 dots for each, 2 has 10 x 20, 3 has 20 x 40 and 4 has 30 x 60. It has the letters of western Europe, and shows a question mark for others |
| `display.width(text, size)` | how many dots wide that is |
| `display.dot(x, y, lit)`, `display.line(x1, y1, x2, y2, lit)`, `display.box(x, y, width, height, lit)` | draw. With `false` for `lit` they make dots dark again |
| `display.bright(share)` | from `0.0`, which is off, to `1.0` |
| `display.turn(over)` | `true` for a screen that is upside down. Call `display.show()` after it |
| `display.shift(columns)` | there are two kinds of these screens, and it asks which one this is. If a strip at the edge shows dots that don't belong there, that went wrong: try `2`, or `0` |

If its wires come loose, the screen comes back by itself with the next picture that is different. A picture that stays for months leaves traces
in such a screen, so switch it off when nobody looks.

Parts not named here usually need only `pins`: a button, relay or anything with one digital wire uses `pins.watch`,
`pins.read` and `pins.turn`, and what gives a voltage uses `pins.volts`.

On a chip the `files` dock keeps small files in the chip's own flash. `read`, `save`, `append`, `exists`, `list` and `remove` work
as everywhere. All files together have about 4 KB, and there are no folders. A power cut in the middle of saving loses only
the newest change. The flash stands about 1.6 million saves, so don't save many times a second. Writing another program
to the chip leaves the files as they are, and that program can read them.

`files.card(choose, beat, into, out)` makes a memory card the place for the `files` dock; it can fail. The pins are CS, SCK,
MOSI and MISO of the reader. The card has to be FAT16 or FAT32, which those of up to 32 GB are when they are new. After that `read`,
`save`, `append`, `exists`, `list`, `remove` and `make_folder` work as everywhere, and a computer can read the card. Nothing
else of the `files` dock is there. Files that the chip writes have no date.

`files.format_card(choose, beat, into, out)` **erases everything on the card**, makes it FAT32, and then does what `files.card`
does. It takes cards from 40 MB on, also those above 32 GB, which are sold with exFAT. It can fail.

An app for phones can do the same, if `perigree` is among its tools. `tools.board()` looks for a chip at the phone's USB
cable. It gives `""` if there is none, `"?"` while the phone asks its owner, and then a port, for
`tools.run("write", "perigree", ["flash", "out.bin", "--port", port, "--steps"], "")`. Call it again every half second until
there is a port. On computers it always gives `""`.

What is different on a chip:

- It has `screen`, `keyboard`, `clock`, `dice`, `pins`, `cable`, `sensors`, `motors`, `display`, `files`, `wifi` and `near`. `screen` and `keyboard` go over the USB cable, or over pins 20
  and 21 at 115200 baud if no computer is there
- `clock.now()` gives the milliseconds since it started, because it doesn't know the date. There is no `clock.local`
- There are about 350 KB for the program and all its values together, so lists of many thousands don't fit
- When the mission has ended, no `clock.ring` waits, no pin, dial or remote is watched and no cable is open, the chip rests until it is restarted. After a
  problem it rests too
- Up to 32 names can wait for `clock.ring` at a time
- `dice` is good for games, and not for secrets, like everywhere

## JSON

`read_json(text)` gives a `Json`, and can fail. Then find things by their path, with dots and
positions, as in `"items.0.name"`:

| Function | Gives |
|---|---|
| `json_text(data, path)`, `json_number`, `json_whole`, `json_truth` | the value there; can fail |
| `json_list(data, path)` | a `list of Json`; can fail |
| `json_at(data, path)` | any piece, as a `Json`; can fail |
| `write_json(data)` | the text again |
| `json_quote(text)` | a text as JSON, with its quotes, to build a request |

When you know what is coming, `read Shape from text` is shorter; see Saving shapes.

## Built-in functions

| Function | Gives |
|---|---|
| `length(list, table or text)` | `whole` |
| `has(table, key)`, `has(list, item)` | `truth`: is it there? |
| `keys(table)` | its keys, as a list |
| `letters(text)`, `split(text, separator)` | `list of text` |
| `join(list of text, separator)` | `text` |
| `part(text, start, count)` | `text`: some of its letters, counted from 0 |
| `find(text, piece)` | `whole`: where the piece starts, or -1 |
| `has(text, piece)`, `starts(text, piece)`, `ends(text, piece)` | `truth` |
| `replace(text, piece, new)`, `trim(text)` | `text`; `trim` removes spaces and lines around it |
| `upper(text)`, `lower(text)` | `text`, for Latin, Greek and Cyrillic letters |
| `code(text)`, `letter(whole)` | the number of its first letter, and back |
| `sort(list)` | the list in order; for `text`, `whole` or `real` |
| `is_whole(text)`, `is_number(text)` | `truth` |
| `to_whole(real or text)` | `whole`; drops decimals; bad text is a problem |
| `to_real(whole or text)` | `real` |
| `round(real)` | `whole`; halves go away from zero |
| `floor(real)` | `whole`, rounding down |
| `sqrt(real)`, `power(real, whole)` | `real` |
| `exp(real)`, `log(real)` | `real`: e to the power of it, and the natural logarithm. Both can fail |
| `raise(real, real)` | `real`: a number above 0 to any power, also `0.5`; can fail |
| `to_list(field)`, `text_of(field of u8)` | a field as a list, and bytes as `text`; see Fields |
| `sin(degrees)`, `cos(degrees)` | `real` from `real` |
| `angle(x, y)` | `real`: the direction of a point, in degrees from 0.0 to 360.0 |
| `abs(n)`, `min(a, b)`, `max(a, b)` | same number type as given |
| `secret(text)`, `reveal(secret)` | see Secrets |
| `save_safely(path, text)` | saves a file so that the power can go at any time; see Pulling the plug. Can fail |

### Dates

`date_of(time)` gives a `Date` with `year`, `month`, `day`, `weekday` (1 is Monday), `hour`,
`minute` and `second`. `time_of(date)` goes back to milliseconds since 1970. `read_time("2026-12-20T18:05:00Z")`
understands times the way websites write them, and can fail.

```
now = date_of(clock.local())
screen.show("{now.day}.{now.month}.{now.year}")
```

`Date`, `Json`, `Secret` and the functions from `floor` to `write_json` that you don't use take no space, and
your own functions and shapes can have those names instead.

## Fields

A field is a row of many small numbers: the dots of a picture, a sound, the weights of a model. A list of `real` takes
8 bytes for each number and gets copied when it is changed in two places. A field takes as little as its kind says.

| Kind | One number | Bytes |
|---|---|---|
| `f32` | `real` with about 7 digits | 4 |
| `f16`, `bf16` | `real` with about 3 digits; `bf16` reaches as far as `f32` | 2 |
| `i8`, `u8` | `whole` from -128 to 127, or from 0 to 255: a byte | 1 |
| `u16` | `whole` from 0 to 65535 | 2 |
| `i32` | `whole` up to about 2 billion, both ways | 4 |

```
dock screen

mission {
  sky = field of f32 with 4
  set sky[2] = 1.5
  screen.show("{sky} {length(sky)} {sky[2]}")
  small = field of i8 from [1, -2, 300]
  bytes = field of u8 from "héllo"
  screen.show("{small} {bytes} {text_of(bytes)}")
}
```

This shows `[0.0, 0.0, 1.5, 0.0] 4 1.5` and `[1, -2, 127] [104, 195, 169, 108, 108, 111] héllo`.

- `field of f32 with n` makes one with n zeros. Its length stays as it is.
- `field of f32 from x` takes a list, another field, or for `u8` a text. Numbers become the nearest that the kind
  has. From a `field of u8` nothing is converted: its bytes get read as numbers of that kind, without copying. If the
  bytes don't divide evenly into numbers, that is a problem.
- `f[i]` and `set f[i] = x` work like in a list, also with `else`.
- `part(f, from, count)` is a view of a piece. It takes no time, whatever the size.
- `to_list(f)` makes a list, `text_of(f)` a text out of bytes; bytes that aren't UTF-8 are a problem. `==` compares numbers.

**Giving a field to a function, another body or another name never copies it.** Only when one of those who have it changes a
number does that one get a copy, so nobody ever sees a change of somebody else, as with lists.

| Files action | What it does |
|---|---|
| `files.map(path)` | gives a file as `field of u8`, at once, whatever its size: the system reads the parts that get used |
| `files.save_field(path, field)` | saves its bytes, the small end first |
| `files.append_field(path, field)` | adds them to the end of a file |

Don't make a mapped file shorter while a program uses it: the system then stops the program. Programs with fields work on Linux, Windows and Android. `perigree run`
compiles them first. Small chips don't have fields.

## The forge

`dock forge` calculates with whole fields. It uses the instructions for eight numbers at a time if the processor has them.
**The results are the same to the last bit on each processor and system**, because everything gets added up in the same order.

Unless it says otherwise, these take and give `field of f32`. Rows lie behind one another in one field.

| Action | What it gives |
|---|---|
| `forge.plus(x, y)`, `forge.multiply(x, y)` | number by number |
| `forge.plus_scaled(x, y, amount)` | x plus amount times y |
| `forge.scale(x, amount)` | each number times amount |
| `forge.dot(x, y)` | `real`: the sum of all products |
| `forge.exp(x)`, `forge.silu(x)`, `forge.gelu(x)` | that function of each number |
| `forge.softmax(x, width)` | each row of this width as shares that add up to 1 |
| `forge.matmul(x, y, rows)` | the product of two matrices; x has this many rows |
| `forge.times(weights, x, rows)` | what a layer with this many rows of weights makes of each row in x. The weights can be of any kind |
| `forge.pack(x, bits)` | `field of u8`: weights with 8 or 4 bits each, in pieces of 32 numbers with a scale, as in GGUF's Q8_0 and Q4_0 |
| `forge.unpack(packed, bits)` | the numbers again, nearly |
| `forge.times_packed(weights, bits, x, rows)` | like `times`, with packed weights. A row has to divide by 32 |
| `forge.join(list of field)` | one field out of a list of them |

And what a language model needs besides:

| Action | What it gives |
|---|---|
| `forge.norm(x, weights, small)` | RMSNorm of each row |
| `forge.angles(from, count, width, base)` | the angles for turned places (RoPE), for this many places from this one on |
| `forge.turn(x, angles, width, beside)` | x turned by them; `beside` is `true` if pairs lie next to each other, `false` if half a head apart |
| `forge.attend(ask, names, values, width, heads, groups)` | attention, where each place sees itself and those before; heads can share names and values in groups |
| `forge.best(x)` | `whole`: the place of the largest number |
| `forge.pick(x, heat, top, share, chance)` | `whole`: a place by chance, out of the likeliest `top` (0 for all) that make up this share. `chance` is a number from 0 to 1, such as `dice.share()` |
| `forge.surprise(x, tokens)` | `real`: how wrong the guesses were, on average (cross entropy) |

`examples/small_mind.peri` runs a whole model with these.

## Working on several cores

```
dock screen

fn count_primes(from: whole, to_: whole) -> whole {
  count = 0
  for n in from to to_ {
    d = 2
    while d * d <= n and n mod d != 0 {
      set d = d + 1
    }
    if d * d > n {
      set count = count + 1
    }
  }
  return count
}

mission {
  parts = crew of count_primes(k * 10000 + 2, k * 10000 + 10001) for k in 0 to 7
  all = 0
  for p in parts {
    set all = all + p
  }
  screen.show(all)
}
```

`crew of f(k, ...) for k in a to b` works out a call for each k, on all cores, and gives a list of the results in order.
The steps after it wait until all are there. The result is always the same as with one core.

- No two can get in each other's way, and that is checked before the program runs: the function has to be one of the program's own, gives something back,
  and only calculates. It can't use docks (except `forge`), launch bodies or send signals.
- It can't `fail`. Deal with problems inside, with `else`. If something does stop one, such as a missing item, the program stops with the
  first of these problems, as it would without a crew.
- What the function takes isn't copied. What it gives back is, except for fields.
- It has to be a line's whole value: `x = crew of ...`, `set x = ...`, `add ... to x` or `return ...`.
- A round costs about 30 millionths of a second, so give each part more to do than that.
- `perigree run` and small chips do the parts one after the other. An Uno has no room for it.

## Reserved words

`dock shape fn body emits on mission launch link send emit set add to if else while for
in return stop skip true false and or not mod list of self orbit`

`use`, `table`, `remove`, `fail`, `read`, `field`, `crew`, `tool`, `test` and `pledge` are only special where they start something. In a test, so are `expect`,
`pretend`, `cut` and `did`.

## Commands

`perigree run`, `build`, `check`, `test`, `profile`, `format` and `core` each take a file. `perigree spec` prints
this reference.

`perigree build file.peri` makes a program for the kind of computer you are using. To choose
another, add one of these. Any of them can build for the others.

| Option | Makes a program for |
|---|---|
| `--for linux` | 64-bit Linux on Intel or AMD chips (x86-64) |
| `--for linux-arm` | 64-bit Linux on ARM chips, such as a Raspberry Pi with a 64-bit system |
| `--for windows` | 64-bit Windows on Intel or AMD chips |
| `--for android` | an app (APK) for 64-bit phones and tablets with Android 7 or later |
| `--for esp32-c3`, `--for esp32`, `--for uno` | small chips; see Small chips |

The program is named `file`, `file.exe` for Windows or `file.apk` for Android, unless you add `-o name`. It behaves the same as `perigree run` and needs nothing else installed. The
one difference is how deeply functions can call themselves before the program is stopped.

With `--steps`, `build` and `flash` also write lines such as ` 42 wrote block 3 of 8`: a number from 0 to 100 in three places,
a space, and what is being done. They are for programs that show it. What a chip says comes after the line with 100.

`perigree check --for esp32-c3 file.peri` (or `esp32` or `uno`) also says when a program uses something that a small chip
doesn't have. For an Uno it also says if the program is too big.

### The flight recorder

`perigree run --record trip.flight file.peri` writes down everything that comes into a program from outside: the time, dice, typing,
files, the web, other programs, and in which order. `perigree run --replay trip.flight file.peri` runs it again with exactly that. The output is the same to the last byte,
also when the program crashed, and nothing outside gets touched: no file is written and nothing is sent.

Repair the program, and replay it: it says when the program got past the problem that stopped it. If the program now does something else than
in the recording, it says where. A program that records or replays is always compiled first.

**A recording holds everything the program read, also passwords and keys**, except for what goes straight into a `secret(...)`. Look after it as you would after those.

To keep a crash from coming back, make a test of it: `perigree test --keep trip.flight file.peri`.

### What takes the time

`perigree profile file.peri` runs a program and looks 1,000 times a second where it is. Then it says which lines took most of the time, and which asked for most memory:

```
stars.peri ran for 2.31 seconds and worked for 2.10 of them. It had at most 48 MB of memory at once.

  time    line
 41.2 %     37 | set sums[row] = sums[row] + weight
 22.0 %     52 | add "star {i}" to names   (making text)
```

The program itself isn't changed for this, so it is as fast as always. For the memory it runs a second time, without showing anything, unless it had to wait for something outside. **So a
program that changes files does that twice.**

`--keep` writes the result to `stars.speed` beside the program. From then on, `profile` compares with that, and says when the program got more than 15 % slower. It then also ends with the
result 1. `--times 5` runs it five times and counts the quickest, which is more exact. `--seconds 10` stops it after that time, for programs that don't end by themselves. `--json` gives all of it as data.

This only works on Linux. The part about memory needs an Intel or AMD chip.

### Repairs, and the language as data

`perigree fix file.peri` repairs mistakes that have one sensible answer: misspelled names, a missing `set`, `=` instead of `==`, `4` where `4.0` is
needed. It tries each repair, and shows only those that solve the problem. `--write` changes the file, and `--json` tells about it as data.

`perigree spec --json` gives the types, docks, actions, signals and chapters of this reference as data, for programs and for AI helpers.

### Programs with a window

`--name "My Game"` sets the window's title and `--with folder` packs in pictures and sounds, for
`run` as well as `build`. On Linux, a window needs an X server, which almost every desktop has,
also with Wayland. Sound needs PulseAudio or PipeWire; without them the program runs silently.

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
| `--backup` | lets the phone copy what the app saves to its Google backup | not copied |
| `--tools folder` | programs for 64-bit ARM Linux that it can run | nothing |
| `--preview folder` | makes a file for `phone.preview` instead of an app; see Previews | an app |
| `--key my.key` | the file with your signing key | `.perigree/android.key` in your home folder |
| `--alias name` | which key, if the file has several | the only one |
| `--answers share,play` | what other apps may ask; see What others ask | nothing |
| `--knows com.example.other` | other apps that it deals with | none |
| `--launch 05040D` | the color behind the app while it starts, with six digits | the phone's own |
| `--widget 4x2` | how large its widget is at first | `4x1` |

The key file is made the first time. Keep it private and keep a copy: an update must be signed
with the same key as the app it replaces.

Keys that were made for other tools work too: `.jks`, `.keystore` and `.p12` files from Java's `keytool`, Android
Studio or a phone, with an RSA or P-256 key, also as base64 text. So a rebuilt app can replace one made with
Java or Kotlin, if it has the same `--id` and a higher `--version`. Put the password in the environment, where others
can't see it, as `PERIGREE_KEY_PASSWORD`. If the file itself has another one, add `PERIGREE_STORE_PASSWORD`. In a
GitHub workflow, with the secrets that Android projects often have:

```yaml
- env:
    KEYSTORE_BASE64: ${{ secrets.KEYSTORE_BASE64 }}
    PERIGREE_KEY_PASSWORD: ${{ secrets.KEY_PASSWORD }}
    PERIGREE_STORE_PASSWORD: ${{ secrets.KEYSTORE_PASSWORD }}
  run: |
    printf %s "$KEYSTORE_BASE64" > "$RUNNER_TEMP/release.jks"
    ./perigree build --for android app.peri --key "$RUNNER_TEMP/release.jks" --alias "${{ secrets.KEY_ALIAS }}"
```

### Previews

An app can show another program without installing it, which is how Stellar Forge IDE tries out what you
write. Build it with `--preview` and a folder, then give the file to `phone.preview`:

```
perigree build --for android --preview try/game game.peri -o game.so
```

The preview runs in a process of its own, so if it stops, the app goes on. Its `files` dock only reaches
the folder you gave, inside the app's private folder. Everything else is as in the app: it has the app's
permissions, and can use the web and the clipboard. A preview can't use the `music`, `fx`, `photos`,
`videos`, `camera`, `widget`, `page`, `tools` and `portal` docks,
`sound.play`, `phone.notify`, `phone.remind`, `phone.work`, `phone.install`, `phone.asked`, `phone.old_settings`, `phone.old_secret`, `phone.last_end`, `phone.small` and `phone.preview`; building one
that does gives the exit code 4.

### Open and sealed builds

Builds are sealed unless you ask for an open one:

| Build | Command | Source inside | Problem messages show |
|---|---|---|---|
| sealed | `perigree build file.peri` | no | line and column numbers |
| open | `perigree build --open file.peri` | all of it, comments included | the file name and source line |

`perigree decompile program` prints the source of an open build in the standard style. Add
`-o name.peri` to save it instead; it never replaces an existing file.

`perigree actions` lists every action and signal with what it takes, for editors.

`perigree check --json file.peri` prints problems as data:

```
{
  "perigree": "0.11.0",
  "file": "file.peri",
  "ok": false,
  "problems": [
    {"kind": "name", "line": 4, "column": 15, "message": "there is nothing called 'hul' here", "hint": "did you mean 'hull'?", "source": "  screen.show(hul)", "file": "file.peri"}
  ]
}
```

`kind` is one of `syntax`, `name`, `type`, `rule` or `running`. `hint` can be `null`.
A syntax problem hides later ones; otherwise all problems are listed. With `run --json`,
problems go to error output so they don't mix with what the program shows.
