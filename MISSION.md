# The mission

**Write it once, and every device can run it and work together, from your pocket to the stars.**

Perigree is made for a time when people travel between the stars. We may not see that time ourselves.
We can still build for the people who will, and much of what they need can be started today.

## Goalposts

Each one counts when it has been shown to work, not when the code is written.

- [x] **1. Liftoff.** A complete app, the music player Stellar Disc, runs from the same code on a phone and a PC.
  Shown in December 2026.
- [x] **2. Orbit.** Perigree runs on a small chip, an ESP32, with no operating system below it. It reads sensors and
  controls something real. Shown in December 2026: an ESP32-C3 reads a knob and thermometers, and an app on a phone
  moves its light over Wi-Fi. Both programs were written to their devices from that phone.
- [ ] **3. Constellation.** A phone, a PC, a server and several small chips work as one, and go on when one of them drops out.
  Shown so far, in December 2026: a phone, a PC and several chips. A light dropped out and came back, and when the
  controller did, the PC took over and handed back later. Only the server is missing.
- [ ] **4. Doctor Moon.** A guardian runs apart from the system it watches. It notices damage and crashes, repairs
  them from a copy known to be good, and writes down what it did. We test it by breaking things on purpose.
  Begun in December 2026 with `examples/doctor_moon.peri`, for computers. Since then small chips
  restart when a program hangs. Still to come: showing Doctor Moon on a real computer for days.
- [ ] **5. Planetary shield.** Armor around the core that adapts. It learns what normal looks like, holds back what
  doesn't fit, remembers attacks and warns the other devices. We test it by attacking it ourselves, on purpose.
  Begun in December 2026 with `examples/shield.peri`, which learns and warns, and blocks nothing yet.
- [ ] **6. Star chart.** A map in three dimensions of real stars, from public data, that you can fly through.
  Begun in December 2026 with the app Stellar Chart: 109,401 stars and our solar system, with the planets within 0.2 degrees of an
  astronomy library. Still to come: millions of stars, with the graphics card.
- [ ] **7. Navigator.** It plans a trip from Earth to Mars that agrees with published numbers. After that come routes between
  stars, with honest travel times.
- [ ] **8. Ship's mind.** An AI at the core that runs on our own hardware, without the internet. It knows the state of every
  device, answers questions about it, and suggests what to do.
- [ ] **9. Autopilot.** It flies a simulated spacecraft from launch to landing, and survives failures that we cause on purpose.
  The guardian, the shield and the AI all have to do their part.
- [ ] **10. First flight.** Perigree runs on something that really leaves the ground, such as a weather balloon, and one
  day perhaps a small satellite.

**The horizon:** a real spacecraft with people aboard. That takes years of proof, and review by many experts.

## The way to the ship's mind

What goalpost 8 needs, spread over the updates before it. Each step is useful by itself, and most bring an earlier
goalpost closer too. The numbers are a plan and will shift when repairs come in between. The order matters more.
A step counts when its proof has been shown.

**First: watching and talking**

- [ ] **v0.60.0, the watch.** The shield learns what is normal and warns, without blocking anything. Boards send their
  logs to one viewer, also while they work with others. Updates over Wi-Fi get in when an old connection holds the place.
  Pins of a wired camera can be chosen. Two small tools for later: random numbers that can be repeated from a
  seed, and a clock that counts in billionths of a second. *(Goalposts 3 and 5)*
  - Proof: a strange device in the network gets noticed, and the same seed gives the same numbers on every system.
- [x] **v0.61.0, the harbor.** Programs can be a web server, with answers that arrive piece by piece, and can let in only the
  home network. Large files are read line by line, and large JSON needs far less memory. Lasting connections (WebSocket)
  go both ways. *(Goalposts 3 and 8)*
  - Proof: 50 visitors at once were all answered within 3 seconds, and a file of 2.1 GB was read with 13 MB of memory.
- [ ] **v0.61.5, machines in the house.** A program behind a portal can use the graphics card, if its owner allows it. Programs
  watch and steer printers for resin, for filament and for paper. *(Goalposts 3 and 8)*
  - Proof so far: the wall opens the right devices and no others, and one program showed three pretend printers, paused and stopped
    prints, and sent a page to a test printer.
    Shown in December 2026: a real card, an RTX 2060, that stays shut behind the wall until its owner opens it.
  - Still open: a real print, and a real paper printer.
- [x] **v0.62.0, the vault, made to last.** It locks files of any size in pieces, with a version in each file, and a password can
  be changed without locking everything again. What older versions locked still opens. Backups can be opened with the tool age, and
  two of three codes give a forgotten password back. *(Goalposts 4 and 8)*
  - Proof: 1.2 GB with 128 MB of memory, all of it for the password. Another program with age's format opens ours, and ours opens its files. A changed
    byte in the head or in the content, a missing end, and pieces in another order get noticed.

**Alongside: two suns** *(goalposts 3 and 4)*

The Core runs everything on one computer. A second one, on another computer, makes a pair that looks after each other.

- [ ] **They watch each other.** Each tells the other every few seconds how it is, and proves that it is genuine. At first they only warn.
- [ ] **A small chip is the judge.** When a sun doesn't hear the other one, it asks the chip that runs the house. If that one still hears
  the other sun, only the link is broken: the asking sun goes to sleep, takes nothing over, and tries to reach the other
  from time to time. If the judge can't be reached either, it stays asleep too, and warns.
- [ ] **Taking over.** Only if neither the sun nor the judge has heard the other one for a while. First the backup of the house, then the shield. When the
  other sun is back, they compare what they know, and it gets its work back.
- [ ] **Repairing over the network.** A sun sends the other a copy of a damaged program. The copy needs a signature.
  - Proof: cut the link, stop a sun, stop the judge, and all of these in turn. At no time do two do the same work.
- [ ] **A map of it all.** The suns, the guardian, programs, chips and services as a small solar system in three dimensions, live, where everything
  can be named and moved to its place.

**Then: hands, with rules**

- [ ] **v0.63.0, the bridge.** Programs offer some of their signals as tools for an AI, and let it read their state. Each tool has a
  level: only look, ask the owner each time, or act freely. The language enforces it, limits how often a tool may be
  used, and writes every use into a log that the guardian seals. *(Goalposts 5 and 8)*
  - Proof: an AI sees the tools of a phone, a PC and a chip in one list and uses one on each. Without a yes, a tool that has to
    ask does nothing.
  - Proof so far: without a yes, nothing happens; two minutes of silence count as a no; a changed log line is noticed.
    A real AI app, Claude Code, found the bridge and connected.
  - Still open: one list for several devices, and an AI that uses a tool by itself.
- [x] **v0.64.0, the flight recorder.** A run can be recorded and played again exactly. The language describes itself as data, and
  offers simple repairs for mistakes. *(Goalposts 4 and 8)*
  - Proof: an outage of the house server, recorded and played again with the same result to the last byte.
    Shown in December 2026, with a house server that took over from its twin.

**Then: the engine**

- [x] **v0.65.0, fields.** Large rows of small numbers that are handed over and never copied, files that open at once whatever their
  size, and the bytes of a text. *(Goalposts 6 and 8)*
  - Proof: 500 MB handed from one body to another in less than a thousandth of a second.
    Shown in December 2026 on Linux, ARM and Windows.
- [x] **v0.66.0, the forge.** Fast math on fields, with the wide instructions of each processor. *(Goalposts 6, 7 and 8)*
  - Proof: the same results as a known library, within a stated tolerance, for all sizes, also odd ones.
    Shown in December 2026: a millionth part off NumPy's for single functions, five millionths for long sums, and the
    same to the last bit on Intel, AMD and ARM chips.
- [ ] **v0.67.0, the crew.** Work spread over all cores, where no two workers can write to the same place. Weights of
  8 and 4 bits, so that larger models fit. *(Goalposts 6, 7 and 8)*
  - Proof: four cores are at least 3.3 times as fast as one. Then the first own model runs without Python, and picks the same
    word as the original at each of 1,000 places.
  - Proof so far: two cores are 1.95 times as fast as one. A test model made with PyTorch, with 28 million numbers, runs without
    Python and picks the same word at all 1,000 places.
    A PC with 12 threads was 5.7 times as fast with all of them, and a phone 4.4 times.
  - Still open: the first own model.
- [x] **v0.68.0, words that hold.** Answers of an AI that always have the shape a program asked for, and a memory that is searched by
  meaning and kept locked. *(Goalpost 8)*
  - Proof: 1,000 tool calls in a row, all of them valid.
    Shown in December 2026: 1,000 calls for 1,000 different lists of tools, from a pretend model that wanted to write anything at all, checked by another
    program. The search found the same ten memories in the same order as a second program, for 200 questions.
- [x] **v0.68.5, trust.** Tests beside the code that make up values, cut the power at every moment and try every order of signals. Pledges that stop a program
  before it does harm, secrets that never show, and a look at where the time goes. *(Goalposts 4 and 8, and what v0.73.0 needs to try out a repair)*
  - Proof: a test finds a file that a power cut leaves half written, and shows none for `save_safely`, at any moment.
    Shown in December 2026, and 7,000 made-up programs with loops over lists did the same when compiled as in the interpreter.
- [x] **v0.68.6, quicker loops.** What a loop works on stays at hand: rows of lists in lists, and shapes in lists. *(Goalpost 4)*
  - Proof: a speed test, with every answer also worked out by a program in C. In December 2026, lists in lists took 2.2 times as long as C (before: 4.9), and lists of shapes 3.4 times (before: 6.4).
- [ ] **v0.69.0, small ears.** Small chips recognize a word or a sound by themselves, and only then wake the rest. The ESP32-S3
  joins the chips, because it is much faster at this. *(Goalposts 3 and 8)*
  - Proof: a chip that knows its word, with less than one false alarm a day.

**Last: full power**

- [ ] **v0.70.0, the reactor.** Programs use libraries of the system, and through them the graphics cards of all makers. This also draws
  the star chart. *(Goalposts 6 and 8)*
  - Proof: the same results as the processor, on a real card and on a pretend one in the tests.
- [ ] **v0.71.0, own training.** What a model needs to learn, in Perigree. *(Goalpost 8)*
  - Proof: a small model learns as well as with the tools of today, within 1%.
- [ ] **v0.72.0, larger minds.** Open models run without other programs, also those that are larger than the card.
  *(Goalpost 8)*
  - Proof: the same words as a known program, at 1,000 places.
- [ ] **v0.73.0, repairs of its own.** The AI suggests a repair, which has to pass the tests and the recorded flight before it stays.
  Anything beyond its level waits for the owner. *(Goalposts 4 and 8)*
  - Proof: a program broken in ten ways. Each gets repaired, or the AI gives up and asks.

With all of these shown, goalpost 8 is mostly a matter of putting them together. The star chart and the navigator, goalposts 6 and 7,
fit in between, as soon as fields and fast math are there.

**Far away, maybe**

- [ ] **Perigree and Blood together.** Blood is another young language with tests and proofs at its heart. Programs of both could work side by side, each doing what it is best at: first behind
  a portal or over the bridge, and later, once programs can use libraries (v0.70.0), directly. Perigree never needs it to work, and nothing of it is inside.
  - It is at a very early stage, so this waits until it has settled down.

## How the AI and the guardian work together

- The AI suggests, and simple fixed rules decide what is allowed. An AI can be wrong, so it never has the only say.
- Everything important works without the AI. If it stops, the ship still flies.
- The guardian is small and simple, so that people can check all of it.
- First comes repair by restoring: restart what failed, or go back to a copy that is known to work.
- Later the AI may write a repair of its own. It is tried in a closed-off place first, has to pass the tests, and
  the old version stays ready to come back.
- The core keeps a sealed copy of the guardian, and the guardian one of the core. Neither puts a copy in place
  without a signature that proves it is genuine, so a sick one can't "repair" a healthy one.
- Every repair is written down, so that people can see what changed and why.

## How the shield learns

- It may become stricter by itself, but only its owner can make it looser. So nobody can teach it to let them in.
- What it blocks on its own runs out after a while, and a few things can never be blocked, so nobody can trick it
  into locking its owner out.
- It is a program built with the language and not a part of it, so that it can change as fast as attacks do.
- No shield stops everything. What gets through is the guardian's work.

## What this asks of us today

- **Predictable:** the same program does the same everywhere.
- **Recovers:** one failing part doesn't take the rest with it.
- **Frugal:** it needs little power and memory.
- **Patient:** devices work together even if an answer takes minutes or hours.
- **Lasting:** someone who has never met us can read the code in fifty years.

When we choose what to build next, we ask which goalpost it brings closer.
