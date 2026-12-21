# Perigee language reference, v0.1.0

This is the whole language. It is short on purpose: paste it into a chat and an AI
can write Perigee. Source files end in `.peri`.

## A program

The top level holds `dock`, `shape`, `fn`, `body` and exactly one `mission`, in any
order. The program starts at the mission. One statement per line, no semicolons.
Comments start with `//` and sit on their own line or at the end of a line.

Shapes and bodies start with a capital letter. Everything else must not.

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

Types are fixed and checked before running. Variables get theirs from their first
value; parameters and shape fields state theirs. Types never convert by themselves.

Lists and shapes are copied when stored or sent, so changing one never affects another.
Bodies are not copied.

Text puts values in with `{ }`. Quotes can't appear inside the braces.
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
  hull = 100                      // private field with its starting value
  emits found(report: text)       // a signal it can send out

  on scan(target: text) {         // what it does when a signal arrives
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

- Bodies share nothing. Fields are private; `self` is the body itself.
- `send` puts a signal in one queue and carries on. The mission finishes first, then
  signals are delivered oldest first. Each `on` block finishes before the next starts.
- `emit` goes to everything linked, in link order. The screen shows it at once; bodies
  get it through the queue. With no links it does nothing.
- The program ends when the queue is empty.

## Docks

Ask for device features at the top: `dock screen, keyboard`.

| Dock | Actions |
|---|---|
| `screen` | `screen.show(x)` prints a line, `screen.write(x)` prints without ending it |
| `keyboard` | `keyboard.ask("Name? ")` gives `text` |
| `clock` | `clock.now()` gives milliseconds since 1970 as `whole` |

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

`orbit` is kept for v0.2.0 and gives an error for now.
