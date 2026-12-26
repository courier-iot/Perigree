# Makes the house programs from one text: for a chip, for a computer, and as examples of the Forge.
# Other examples for boards become templates of the Forge here too. After it, 'perigree format' them.
#   python3 tools/house.py <folder of Stellar-Forge-IDE>
import os
import re
import sys
CORE=r'''//[chip
// The controller of a house: a board that all lights and plugs join, and phones too. It knows
// what each of them does, notices when one drops out, and tells it what it did when it's back.
//]
//[pc
// A controller for the house on a computer or a server, for Linux and Windows. It is the same as
// house_hub.peri has for a board. Leave it running and it is the backup: when the board with rank
// 1 is gone it takes over within about 10 seconds, and hands back when that is there again.
//   perigree build examples/house_server.peri
//]
//
// There can be several. The one with the lowest rank runs the house, and the others are its
// backups: they know all that it knows, and the next one takes over if it's gone.
//
//[chip
// {WHO}
//
// First write the name of your Wi-Fi and its password at the bottom, and {SECRET}
// A knob is not needed: with one, set 'knob' to its pin. Its outer legs go to 3.3
// and GND. The BOOT button chooses what the knob turns: all lights, or one after the other.
dock wifi, near, pins, clock, files, screen
//]
//[pc
// All of them need the same code, and the same family at the bottom.
dock near, clock, files, screen
//]

shape Part {
  name: text
  // "light" or "plug"
  kind: text
  // From 0 to 1.
  share: real
  // Who it is here, and when it last said something.
  who: text
  last: whole
  here: truth
}

body House {
  // 1 runs the house. Give a backup 2, and the next one 3.
  rank = {RANK}
  code = "STAR-2077"
//[chip
  // The knob's pin, or -1.
  knob = -1
  // This light shines while everything is here.
  lamp = 2
  boot = 0
  // With a password of 8 letters or more, this board opens a Wi-Fi of its own for the lights and
  // plugs. Then write this name and password into them. The controller can be in your Wi-Fi at the
  // same time, so phones find it there; without one at home, take out the line with wifi.join.
  own_name = "Stellar House"
  own_password = ""
  own_open = false
  inside = 0
//]

  parts = [] of Part
  // "off", "look" for a better one, "guest" of it, or "lead"
  role = "off"
  joining = false
  changed_ = false
  // When the one in charge last said something.
  heard_at = 0
//[chip
  chosen = -1
  turned = -1.0
//]

  on begin() {
//[chip
    // Whoever knows the code can put a new program on the board over the Wi-Fi.
    wifi.updates("House controller {rank}", code)
//]
//[chip
    pins.turn(lamp, false)
    pins.watch(boot)
    if own_password != "" and rank == 1 {
      wifi.host(own_name, own_password)
    }
    if knob >= 0 {
      clock.ring("knob", 0.1)
    }
//]
    // What was here before the power went away.
    for line in split(files.read("house.txt") else "", "\n") {
      pieces = split(line, " ")
      if length(pieces) >= 3 {
        add Part { name = after(line, 2), kind = pieces[0], share = to_real(pieces[1]) else 0.0, who = "", last = 0, here = false } to parts
      }
    }
    clock.ring("count", 1.0)
    clock.ring("tell", 5.0)
//[pc
    send self.start()
//]
  }

//[chip
  on connected(address: text) {
    screen.show("In the Wi-Fi at {address}")
    if role == "off" {
      send self.start()
    }
  }

  on opened(address: text) {
    screen.show("The Wi-Fi {own_name} is open. In there I am {address}")
    set own_open = true
    if role == "off" {
      send self.start()
    }
  }

  on lost() {
    screen.show("The Wi-Fi is gone. Trying again")
    if own_open {
      // Those in our own don't notice.
      return
    }
    set role = "off"
    set joining = false
    near.leave()
  }

  on refused(why: text) {
    screen.show("{why}. Trying again")
  }

//]
  // ---- who runs the house ----

  on start() {
    if rank == 1 {
      send self.lead()
    } else {
      send self.look()
    }
  }

  on look() {
    set role = "look"
    set joining = false
    near.search()
    // If nobody better answers until then, it's our turn.
    clock.ring("claim", 2.0 + 2.0 * to_real(rank - 1))
  }

  on lead() {
    set role = "lead"
    set joining = false
    for i in 0 to length(parts) - 1 {
      set parts[i].here = false
    }
    screen.show("{room_name(rank)} runs the house")
//[chip
    if own_password != "" and rank > 1 {
      // The one that had this Wi-Fi is gone, so open it here.
      wifi.host(own_name, own_password)
    }
//]
    near.host(room_name(rank), code)
    clock.ring("others", 5.0)
//[pc
    clock.ring("alone", 40.0)
//]
    send self.show_health()
  }

  on found(room: text, address: text) {
    their = room_rank(room)
    own = near.address()
    if their == 0 or address == own or joining {
      return
    }
    if role == "look" or role == "lead" and (their < rank or their == rank and number(address) < number(own)) {
      if role == "lead" {
        screen.show("{room} is back, so it runs the house again")
//[chip
        if own_password != "" and rank > 1 {
          wifi.host("", "")
          set own_open = false
        }
//]
      }
      set role = "look"
      set joining = true
      clock.forget("claim")
      near.join(address, "Backup {rank}", code)
    }
  }

  on trouble(why: text) {
    if role == "look" {
      send self.look()
    } else if role == "lead" {
      screen.show(why)
    }
  }

  on met(who: text) {
    if role == "lead" {
      // A phone wants to know everything at once.
      for one in parts {
        near.tell(who, told(one))
      }
    } else {
      set role = "guest"
      set heard_at = clock.now()
      set joining = false
      clock.forget("claim")
      screen.show("{who} runs the house. I am ready to take over")
      // It may have been off, and not know what happened since.
      for one in parts {
        near.say("was {one.kind} {one.share} {one.name}")
      }
    }
  }

  on gone(who: text) {
    if role == "guest" {
      screen.show("{who} is gone")
      send self.look()
      return
    }
    for i in 0 to length(parts) - 1 {
      if parts[i].who == who and parts[i].here {
        send self.away(i)
      }
    }
  }

  // ---- lights and plugs ----

  on away(i: whole) {
    set parts[i].here = false
    screen.show("{parts[i].name} dropped out")
    near.say(told(parts[i]))
    send self.show_health()
  }

  on heard(who: text, words: text) {
    set heard_at = clock.now()
    pieces = split(words, " ")
    if length(pieces) >= 3 and pieces[0] == "set" {
      // "set 0.5 Desk lamp", or "set 0 *" for all of them
      send self.change(after(words, 2), to_real(pieces[1]) else 0.0, true)
      return
    }
    if length(pieces) < 4 {
      return
    }
    // "part light 0.5 Desk lamp"
    what = pieces[0]
    name = after(words, 3)
    share = to_real(pieces[2]) else 0.0
    at = place_of(parts, name)
    if role != "lead" {
      // What the one in charge says.
      if what == "there" or what == "away" {
        send self.learn(name, pieces[1], share, what == "there")
      }
      return
    }
    if what == "was" {
      // From a backup. Whoever is here knows it better.
      if at < 0 {
        send self.learn(name, pieces[1], share, false)
      } else if not parts[at].here {
        send self.learn(name, pieces[1], share, false)
      }
      return
    }
    if what != "part" and what != "fresh" {
      return
    }
    if at >= 0 and parts[at].here and parts[at].who != who and clock.now() - parts[at].last < 4000 {
      near.tell(who, "taken")
      return
    }
    if at < 0 {
      set at = length(parts)
      add Part { name = name, kind = pieces[1], share = share, who = who, last = clock.now(), here = false } to parts
      send self.remember()
    }
    if what == "fresh" {
      // It has just begun. So it goes on with what we know.
      set share = parts[at].share
      near.tell(who, "set {share}")
    }
    news = not parts[at].here or parts[at].share != share
    if not parts[at].here {
      screen.show("{name} is here")
    }
    if parts[at].share != share {
      send self.remember()
    }
    set parts[at].who = who
    set parts[at].share = share
    set parts[at].last = clock.now()
    set parts[at].here = true
    if news {
      near.say(told(parts[at]))
      send self.show_health()
    }
  }

  on learn(name: text, kind: text, share: real, here: truth) {
    at = place_of(parts, name)
    if at < 0 {
      add Part { name = name, kind = kind, share = share, who = "", last = 0, here = here } to parts
      send self.remember()
    } else {
      if parts[at].share != share {
        send self.remember()
      }
      set parts[at].share = share
      set parts[at].here = here
    }
  }

  // Everyone gets told at once, and what really happens comes back from the part itself.
  on change(name: text, share: real, plugs: truth) {
    if role == "guest" {
      near.say("set {share} {name}")
      return
    }
    for i in 0 to length(parts) - 1 {
      if parts[i].name == name or name == "*" and (plugs or parts[i].kind == "light") {
        set parts[i].share = max(0.0, min(1.0, share))
        if parts[i].here {
          near.tell(parts[i].who, "set {parts[i].share}")
        }
        near.say(told(parts[i]))
        send self.remember()
      }
    }
  }

  // Keep it, but not for each bit that a knob turns.
  on remember() {
    set changed_ = true
    clock.ring("keep", 3.0)
  }

  on keep() {
    if changed_ {
      set changed_ = false
      lines = [] of text
      for one in parts {
        add "{one.kind} {one.share} {one.name}" to lines
      }
      files.save("house.txt", join(lines, "\n")) else problem {
        screen.show(problem)
      }
    }
  }

  on show_health() {
//[chip
    all = length(parts) > 0
    for one in parts {
      if not one.here {
        set all = false
      }
    }
    pins.turn(lamp, all and role == "lead")
//]
  }

//[chip
  on changed(pin: whole, high: truth) {
    if pin == boot and not high {
      set chosen = chosen + 1
      if chosen >= length(parts) {
        set chosen = -1
      }
      // Only go on once the knob is turned.
      set turned = -1.0
      if chosen < 0 {
        screen.show("The knob turns all lights")
      } else {
        screen.show("The knob turns {parts[chosen].name}")
      }
    }
  }

  on turn_knob() {
    // The ends of a knob are never quite 0 and 3.1 volts.
    share = max(0.0, min(1.0, (pins.volts(knob) - 0.15) / 2.8))
    if turned < 0.0 {
      set turned = share
    } else if abs(share - turned) > 0.02 {
      set turned = share
      now = to_real(round(share * 100.0)) / 100.0
      if chosen < 0 {
        send self.change("*", now, false)
      } else {
        send self.change(parts[chosen].name, now, true)
      }
    }
  }

//]
  on rang(name: text) {
    if name == "claim" {
      if role == "look" and not joining {
        send self.lead()
      }
    } else if name == "others" {
      if role == "lead" {
        near.search()
        clock.ring("others", 8.0)
      }
//[pc
    } else if name == "alone" {
      here = false
      for one in parts {
        if one.here {
          set here = true
        }
      }
      if role == "lead" and not here {
        screen.show("No light or plug has come. If this computer has a firewall, it has to let in port 47474. On Linux: sudo ufw allow 47474")
      }
//]
    } else if name == "keep" {
      send self.keep()
    } else if name == "count" {
      if role == "guest" and clock.now() - heard_at > 10000 {
        // The one in charge says something every 4 seconds.
        near.leave()
        send self.gone("The one in charge")
      }
      // Each part says every 3 seconds that it's here.
      for i in 0 to length(parts) - 1 {
        if role == "lead" and parts[i].here and clock.now() - parts[i].last > 10000 {
          send self.away(i)
        }
      }
//[chip
      if own_open and wifi.guests() != inside {
        set inside = wifi.guests()
        screen.show("Boards in {own_name}: {inside}")
      }
//]
      clock.ring("count", 1.0)
    } else if name == "tell" {
      if role == "lead" {
        near.say("lead")
        for one in parts {
          near.say(told(one))
        }
      }
      clock.ring("tell", 4.0)
//[chip
    } else if name == "knob" {
      send self.turn_knob()
      clock.ring("knob", 0.1)
//]
    }
  }
}

fn room_name(rank: whole) -> text {
  if rank == 1 {
    return "House"
  }
  return "House {rank}"
}

// The rank of a controller by its room, or 0 if it isn't one.
fn room_rank(room: text) -> whole {
  if room == "House" {
    return 1
  }
  if starts(room, "House ") {
    return to_whole(part(room, 6, length(room))) else 0
  }
  return 0
}

// An address as one number, so that two with the same rank agree on who goes first.
fn number(address: text) -> whole {
  sum = 0
  for piece in split(split(address, ":")[0], ".") {
    set sum = sum * 256 + (to_whole(piece) else 0)
  }
  return sum
}

fn told(one: Part) -> text {
  if one.here {
    return "there {one.kind} {one.share} {one.name}"
  }
  return "away {one.kind} {one.share} {one.name}"
}

// All after the first words.
fn after(words: text, count: whole) -> text {
  pieces = split(words, " ")
  rest = [] of text
  for i in count to length(pieces) - 1 {
    add pieces[i] to rest
  }
  return join(rest, " ")
}

fn place_of(parts: list of Part, name: text) -> whole {
  for i in 0 to length(parts) - 1 {
    if parts[i].name == name {
      return i
    }
  }
  return -1
}

mission {
  house = launch House
//[chip
  link wifi.joined -> house.connected
  link wifi.opened -> house.opened
  link wifi.left -> house.lost
  link wifi.failed -> house.refused
  link pins.changed -> house.changed
//]
  link near.found -> house.found
  link near.joined -> house.met
  link near.left -> house.gone
  link near.heard -> house.heard
  link near.failed -> house.trouble
  link clock.rang -> house.rang
  // The same in all of them, or they don't find each other.
  near.family("my house")
//[chip
  screen.show("Looking for the Wi-Fi")
  send house.begin()
  wifi.join({WIFI})
//]
//[pc
  send house.begin()
//]
}
'''
def cut(t,keep,drop):
    t=re.sub(r'(?ms)^//\[%s\n.*?^//\]\n'%drop,'',t)
    return re.sub(r'(?m)^//(\[%s|\])\n'%keep,'',t)
def fill(t,**k):
    for a,b in k.items(): t=t.replace('{'+a+'}',b)
    return t
EX=os.path.join(os.path.dirname(os.path.abspath(__file__)),'..','examples','')
TP=os.path.join(sys.argv[1],'pack','templates','')
def out(p,t): open(p,'w').write(t)
if __name__=='__main__':
    chip=cut(CORE,'chip','pc'); pc=cut(CORE,'pc','chip')
    ex=dict(WHO="The lights and plugs run house_part.peri, and the phone or computer house.peri.\n//   perigree flash examples/house_hub.peri",SECRET="don't put this file on\n// the internet.",WIFI='"YOUR WI-FI", "ITS PASSWORD"',RANK='1')
    out(EX+'house_hub.peri',fill(chip,**ex)); out(EX+'house_server.peri',fill(pc,RANK='2'))
    out(TP+'esp32_house.peri',fill(chip,WHO="The lights and plugs run the example House part, and phones the example House.",SECRET="don't put this project\n// on a public GitHub.",WIFI='"name of your Wi-Fi", "its password"',RANK='1'))
    def tpl(src,dst,*prs):
        s=open(EX+src).read()
        for a,b in prs:
            assert a in s,(dst,a); s=s.replace(a,b)
        out(TP+dst,s)
    wifi=('"YOUR WI-FI", "ITS PASSWORD"','"name of your Wi-Fi", "its password"')
    p=[("// A light or a plug of the house. It joins the controller, which runs house_hub.peri, and does\n// what that says.","// A light or a plug of the house. It joins the controller, another board with the example\n// House controller, and does what that says."),("//   perigree flash examples/house_part.peri\n",""),("Don't put this file on the internet.","Don't put this project on a public GitHub."),wifi]
    tpl('house_part.peri','chip_part.peri',*p)
    tpl('house_part.peri','esp32_part.peri',*p,('  pin = 8\n','  pin = 2\n'),('  low = true\n','  low = false\n'),('  boot = 9\n','  boot = 0\n'),('// Whether it is on while its pin is low, as the light on a C3 board and many relays are.','// Whether it is on while its pin is low, as many relays are.'),('  // "light" can be','  // On a camera board use pin 4, which is a very bright light.\n  // "light" can be'))
    tpl('house.peri','house_all.peri',("controller, which runs house_hub.peri, or a backup,","controller, an ESP32 with the example House controller, or a backup,"),("//   perigree build examples/house.peri --for android\n",""))
    tpl('camera_board.peri','esp32_camera.peri',("// camera_view.peri is the other side. With a memory card in the board, photos can stay there, and\n// the app can look at them, save them and delete them. Without one everything else works.\n","// The example Camera view, for phones, is the other side. With a memory card in the board, photos\n// can stay there, and the app can look at them, save them and delete them. Without one everything\n// else works.\n"),("//   perigree flash examples/camera_board.peri\n",""),("and don't put this file on the\n// internet then.","and don't put this project on\n// a public GitHub then."),('; SPEC.md says which wire goes where','. The guide says which wire goes where'),wifi)
    tpl('camera_view.peri','camera_view.peri',("What a camera board sees, live on a phone or a computer in the same Wi-Fi. The board runs\n// camera_board.peri.","What a camera board sees, live on a phone in the same Wi-Fi. The board runs the example\n// Camera."),("//   perigree build examples/camera_view.peri --for android\n",""))
    f=lambda n: ("//   perigree flash examples/%s\n"%n,"")
    secret=("don't put this file on the internet","don't put this project on a public GitHub")
    tpl('servo.peri','chip_servo.peri',f('servo.peri'))
    board=("Red goes to 5V and never to 3.3, brown to G. If the board restarts when they move, they need a\n// 5 volt supply of their own, whose minus also goes to G.","Red goes to 5V and never to 3.3, brown to G. On a breakout board with yellow, red and black pins the\n// plug fits with orange on yellow, once the jumper for the red ones is at 5V. If the board restarts\n// when they move, they need a 5 volt supply of their own, whose minus also goes to G.")
    tpl('servo.peri','esp32_servo.peri',f('servo.peri'),('goes to pin 3, and to pin 4','goes to pin 18, and to pin 19'),('across = 3\n','across = 18\n'),('upward = 4\n','upward = 19\n'),board)
    ear=[('SCK goes to pin 5, WS to pin 6, SD to pin 7','SCK goes to pin 26, WS to pin 25, SD to pin 33')]
    ear2=[('SCK goes to pin 5, WS to pin 6, SD to\n// pin 7','SCK goes to pin 26, WS to pin 25, SD to\n// pin 33')]
    tpl('ears.peri','chip_ears.peri',f('ears.peri'))
    tpl('ears.peri','esp32_ears.peri',f('ears.peri'),*ear,('5, 6, 7','26, 25, 33'),('light = 8\n','light = 2\n'),('low = true','low = false'),('pins.turn(8, true)','pins.turn(2, false)'),(', as on a C3 board',''))
    hear=[f('house_ears.peri'),("The controller runs house_hub.peri, and\n// the lights house_part.peri.","The controller runs the example\n// House controller, and the lights House part.\n//"),secret,wifi]
    tpl('house_ears.peri','chip_house_ears.peri',*hear)
    tpl('house_ears.peri','esp32_house_ears.peri',*hear,*ear2,('5, 6, 7','26, 25, 33'))
    neck=[f('camera_neck.peri'),("That one runs camera_board.peri. In the app, camera_view.peri, hold","That one runs the example Camera. In the app, Camera view, hold"),("don't put this file on the\n// internet then","don't put this project on\n// a public GitHub then"),wifi]
    neck.append(("After servo_limits.peri ran on this board, the places that you\n  // marked there count instead.","After the example Servo limits ran on this board, the places\n  // that you marked there count instead."))
    tpl('camera_neck.peri','chip_neck.peri',*neck)
    b2=("Red goes to 5V and never to 3.3, brown to G. If the board restarts when they move, they\n// need a 5 volt supply of their own, whose minus also goes to G.","Red goes to 5V and never to 3.3, brown to G. On a breakout board with yellow, red and\n// black pins the plug fits with orange on yellow, once the jumper for the red ones is at 5V. If the\n// board restarts when they move, they need a 5 volt supply of their own, whose minus also goes to G.")
    tpl('camera_neck.peri','esp32_neck.peri',*neck,('goes to pin 3, and','goes to pin 18, and'),('// to pin 4.','// to pin 19.'),('across_pin = 3\n','across_pin = 18\n'),('upward_pin = 4\n','upward_pin = 19\n'),b2)
    lim=[f('servo_limits.peri')]
    tpl('servo_limits.peri','chip_limits.peri',*lim)
    tpl('servo_limits.peri','esp32_limits.peri',*lim,('goes to pin 3, and to pin 4','goes to pin 18, and to pin 19'),('across = 3\n','across = 18\n'),('upward = 4\n','upward = 19\n'),('boot = 9\n','boot = 0\n'))
    tpl('little_screen.peri','chip_screen.peri',f('little_screen.peri'))
    tpl('little_screen.peri','esp32_screen.peri',f('little_screen.peri'),('SDA goes to pin 0, SCL to\n// pin 1, VCC to 3.3 and GND to G.','SDA goes to pin 21, SCL to\n// pin 22, VCC to 3.3 and GND to G.'),('display.open(0, 1)','display.open(21, 22)'))
    tpl('sound_screen.peri','chip_sound.peri',f('sound_screen.peri'))
    tpl('sound_screen.peri','esp32_sound.peri',f('sound_screen.peri'),('SDA goes to pin 0, SCL to pin 1','SDA goes to pin 21, SCL to pin 22'),('SCK goes to pin 5, WS to pin 6, SD to pin 7','SCK goes to pin 26, WS to pin 25, SD to pin 33'),('sensors.loud(5, 6, 7)','sensors.loud(26, 25, 33)'),('sensors.claps(5, 6, 7)','sensors.claps(26, 25, 33)'),('display.open(0, 1)','display.open(21, 22)'))
