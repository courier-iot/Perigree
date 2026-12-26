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
- [ ] **6. Star chart.** A map in three dimensions of real stars, from public data, that you can fly through.
- [ ] **7. Navigator.** It plans a trip from Earth to Mars that agrees with published numbers. After that come routes between
  stars, with honest travel times.
- [ ] **8. Ship's mind.** An AI at the core that runs on our own hardware, without the internet. It knows the state of every
  device, answers questions about it, and suggests what to do.
- [ ] **9. Autopilot.** It flies a simulated spacecraft from launch to landing, and survives failures that we cause on purpose.
  The guardian, the shield and the AI all have to do their part.
- [ ] **10. First flight.** Perigree runs on something that really leaves the ground, such as a weather balloon, and one
  day perhaps a small satellite.

**The horizon:** a real spacecraft with people aboard. That takes years of proof, and review by many experts.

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
