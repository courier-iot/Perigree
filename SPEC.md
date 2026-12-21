# Perigee language reference, v0.8.1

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
| `files` | see below |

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
  "perigee": "0.8.1",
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
