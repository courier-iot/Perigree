//! Writes the few small classes that Android insists on.
//!
//! An app made by Perigree is machine code. But some things reach an app only
//! through a class of its own, made for Android's virtual machine: keeping music
//! going, the buttons on headphones, reminders, and the answer when someone has
//! picked a file. These classes pass everything straight on to the program.
//! They are written here instruction by instruction, so no Java is involved.
//! Apps that don't need them don't get them.

use std::collections::BTreeSet;

const MAIN: &str = "Lapp/perigree/Main;";
const LOOK: &str = "Lapp/perigree/Look;";
const BACK: &str = "Lapp/perigree/Back;";
const EAR: &str = "Lapp/perigree/Ear;";
const EYE: &str = "Lapp/perigree/Eye;";
const THEATER: &str = "Lapp/perigree/Theater;";
const PLAYER: &str = "Landroid/media/MediaPlayer;";
const SCREEN: &str = "Landroid/app/Activity;";
const STAGE: &str = "Lapp/perigree/Stage;";
const TOUCH: &str = "Landroid/view/MotionEvent;";
const CANVAS: &str = "Landroid/graphics/Canvas;";
const DONE: &str = "Landroid/media/MediaPlayer$OnCompletionListener;";
const LENS: &str = "Landroid/hardware/Camera;";
const KEEPER: &str = "Lapp/perigree/Keeper;";
const BUTTONS: &str = "Lapp/perigree/Buttons;";
const BELL: &str = "Lapp/perigree/Bell;";
const VISIT: &str = "Lapp/perigree/Visit;";
const GUIDE: &str = "Lapp/perigree/Guide;";
const PLUG: &str = "Lapp/perigree/Plug;";
const WEB: &str = "Landroid/webkit/WebView;";
const FACE: &str = "Lapp/perigree/Face;";
const ANSWER: &str = "Lapp/perigree/Answer;";
const TYPIST: &str = "Lapp/perigree/Typist;";
const WIRE: &str = "Lapp/perigree/Wire;";
const INTENT: &str = "Landroid/content/Intent;";
const NOTE: &str = "Landroid/app/Notification;";
const MANAGER: &str = "Landroid/app/NotificationManager;";
const OBJECT: &str = "Ljava/lang/Object;";
const STRING: &str = "Ljava/lang/String;";
const PARCEL: &str = "Landroid/os/Parcelable;";

/// Whose method it is, its name, what it takes and what it gives.
type Method = (&'static str, &'static str, &'static [&'static str], &'static str);

/// Whose number it is, its kind and its name.
type Field = (&'static str, &'static str, &'static str);
const READY: Field = (MAIN, "Z", "ready");
const LETTERS: &str = "Ljava/lang/CharSequence;";

/// What we call to pass something on: what it is, a number and a thing.
const SAY: Method = (MAIN, "say", &["I", "J", OBJECT], "V");
/// The same on the program's side. It only exists once the program is ready.
const TELL: Method = (MAIN, "tell", &["I", "J", OBJECT], "V");
const EXTRA: Method = (INTENT, "getParcelableExtra", &[STRING], PARCEL);
const NUMBER: Method = (INTENT, "getIntExtra", &[STRING, "I"], "I");

const WAKE: Method = (FACE, "wake", &["Landroid/content/Context;", INTENT], "V");
const RISE: Method = (FACE, "rise", &["Landroid/content/Context;", INTENT], "V");

/// One instruction. The numbers are registers, unless they have a name.
enum Op {
    Return,
    ReturnNumber(u8),
    ReturnThing(u8),
    /// Put a small number in a register, or in two for a long one.
    Small(u8, i8),
    Long(u8, i16),
    Widen(u8, u8),
    /// A real as a long number.
    Whole(u8, u8),
    Text(u8, &'static str),
    /// A class itself, as a thing.
    Kind(u8, &'static str),
    /// Make sure that a thing is of this class.
    Cast(u8, &'static str),
    /// Go on that many units further if the register is zero.
    IfZero(u8, i16),
    Ready(u8),
    Large(u8, u32),
    /// Put a number, from the first register, in a field of the thing in the second.
    Put(u8, u8, Field),
    New(u8, &'static str),
    /// The way of calling, the method and its registers.
    Call(u8, Method, &'static [u8]),
    Result(u8),
    ResultThing(u8),
}
use Op::*;

const VIRTUAL: u8 = 0x6E;
const SUPER: u8 = 0x6F;
const DIRECT: u8 = 0x70;
const STATIC: u8 = 0x71;

struct Code {
    method: Method,
    access: u32,
    /// How many registers there are; what a method takes is in the last ones.
    registers: u16,
    ops: Vec<Op>,
}

struct Class {
    name: &'static str,
    parent: &'static str,
    also: &'static [&'static str],
    methods: Vec<Code>,
}

fn classes() -> Vec<Class> {
    let begin = |name: &'static str, parent: &'static str| Code {
        method: (name, "<init>", &[], "V"),
        access: 0x10001,
        registers: 1,
        ops: vec![Call(DIRECT, (parent, "<init>", &[], "V"), &[0]), Return],
    };
    let on = |method: Method, registers: u16, ops: Vec<Op>| Code { method, access: 1, registers, ops };
    // A button without a number: only say which.
    let button = |name: &'static str, n: i8| {
        on((BUTTONS, name, &[], "V"), 5, vec![Small(0, n), Long(1, 0), Small(3, 0), Call(STATIC, SAY, &[0, 1, 2, 3]), Return])
    };
    const ACTIVITY: &str = "Landroid/app/NativeActivity;";
    const SERVICE: &str = "Landroid/app/Service;";
    const RECEIVER: &str = "Landroid/content/BroadcastReceiver;";
    const CALLBACK: &str = "Landroid/media/session/MediaSession$Callback;";
    const CONTEXT: &str = "Landroid/content/Context;";
    const VIEW: &str = "Landroid/view/View;";
    const BASE: &str = "Landroid/view/inputmethod/BaseInputConnection;";
    const SETTINGS: &str = "Landroid/webkit/WebSettings;";
    const JAR: &str = "Landroid/webkit/CookieManager;";
    const CLIENT: &str = "Landroid/webkit/WebViewClient;";
    const CLASS: &str = "Ljava/lang/Class;";
    const VIEWS: &str = "Landroid/widget/RemoteViews;";
    const FILE: &str = "Ljava/io/File;";
    const BITMAP: &str = "Landroid/graphics/Bitmap;";
    const LATER: &str = "Landroid/app/PendingIntent;";
    const WIDGETS: &str = "Landroid/appwidget/AppWidgetManager;";
    const NAME: &str = "Landroid/content/ComponentName;";
    const EDITOR: &str = "Landroid/view/inputmethod/EditorInfo;";
    // Letters that were typed, and how many to take away before the cursor.
    let typed = |name: &'static str, n: u32| {
        on(
            (WIRE, name, &[LETTERS, "I"], "Z"),
            6,
            vec![Large(0, n), Long(1, 0), Call(STATIC, SAY, &[0, 1, 2, 4]), Small(0, 1), ReturnNumber(0)],
        )
    };
    let erased = |name: &'static str| {
        on(
            (WIRE, name, &["I", "I"], "Z"),
            7,
            vec![Large(0, 13), Widen(1, 5), Small(3, 0), Call(STATIC, SAY, &[0, 1, 2, 3]), Small(0, 1), ReturnNumber(0)],
        )
    };
    vec![
        // The app itself, which hears what someone picked.
        Class {
            name: MAIN,
            parent: ACTIVITY,
            also: &[],
            methods: vec![
                begin(MAIN, ACTIVITY),
                Code {
                    method: SAY,
                    access: 9,
                    registers: 5,
                    ops: vec![Ready(0), IfZero(0, 5), Call(STATIC, TELL, &[1, 2, 3, 4]), Return],
                },
                Code { method: TELL, access: 0x109, registers: 0, ops: vec![] },
                on(
                    (MAIN, "onActivityResult", &["I", "I", INTENT], "V"),
                    8,
                    vec![Widen(1, 6), Call(STATIC, SAY, &[5, 1, 2, 7]), Return],
                ),
                // Another app wants something while this one is open.
                on((MAIN, "onNewIntent", &[INTENT], "V"), 5, vec![Large(0, 30), Long(1, -1), Call(STATIC, SAY, &[0, 1, 2, 4]), Return]),
            ],
        },
        // The same for a preview of another app.
        Class { name: LOOK, parent: MAIN, also: &[], methods: vec![begin(LOOK, MAIN)] },
        // Going back, on phones that show where that leads. Older ones never look at this.
        Class {
            name: BACK,
            parent: OBJECT,
            also: &["Landroid/window/OnBackInvokedCallback;"],
            methods: vec![
                begin(BACK, OBJECT),
                on((BACK, "onBackInvoked", &[], "V"), 5, vec![Large(0, 15), Long(1, 0), Small(3, 0), Call(STATIC, SAY, &[0, 1, 2, 3]), Return]),
            ],
        },
        // Hears when a radio is ready, or can't be played.
        Class {
            name: EAR,
            parent: OBJECT,
            also: &["Landroid/media/MediaPlayer$OnPreparedListener;", "Landroid/media/MediaPlayer$OnErrorListener;"],
            methods: vec![
                begin(EAR, OBJECT),
                on((EAR, "onPrepared", &[PLAYER], "V"), 5, vec![Large(0, 24), Long(1, -1), Call(STATIC, SAY, &[0, 1, 2, 4]), Return]),
                on(
                    (EAR, "onError", &[PLAYER, "I", "I"], "Z"),
                    7,
                    vec![Large(0, 25), Long(1, -1), Call(STATIC, SAY, &[0, 1, 2, 4]), Small(0, 1), ReturnNumber(0)],
                ),
            ],
        },
        // Gets what the camera sees, and photos.
        Class {
            name: EYE,
            parent: OBJECT,
            also: &["Landroid/hardware/Camera$PreviewCallback;", "Landroid/hardware/Camera$PictureCallback;"],
            methods: vec![
                begin(EYE, OBJECT),
                on((EYE, "onPreviewFrame", &["[B", LENS], "V"), 6, vec![Large(0, 27), Long(1, 0), Call(STATIC, SAY, &[0, 1, 2, 4]), Return]),
                on((EYE, "onPictureTaken", &["[B", LENS], "V"), 6, vec![Large(0, 28), Long(1, -1), Call(STATIC, SAY, &[0, 1, 2, 4]), Return]),
            ],
        },
        // Shows a video on the whole screen. What is on it, and what touching it does, is up
        // to stage.peri, so this only passes on what happens.
        Class {
            name: THEATER,
            parent: SCREEN,
            also: &["Landroid/media/MediaPlayer$OnPreparedListener;", DONE, "Landroid/media/MediaPlayer$OnErrorListener;"],
            methods: vec![
                begin(THEATER, SCREEN),
                on(
                    (THEATER, "onCreate", &["Landroid/os/Bundle;"], "V"),
                    6,
                    vec![
                        Call(SUPER, (SCREEN, "onCreate", &["Landroid/os/Bundle;"], "V"), &[4, 5]),
                        // Android may bring this back without the program, long after.
                        Ready(0),
                        IfZero(0, 11),
                        Large(0, 63),
                        Long(1, 0),
                        Call(STATIC, SAY, &[0, 1, 2, 4]),
                        Return,
                        Call(VIRTUAL, (THEATER, "finish", &[], "V"), &[4]),
                        Return,
                    ],
                ),
                on((THEATER, "onPrepared", &[PLAYER], "V"), 5, vec![Large(0, 64), Long(1, 0), Call(STATIC, SAY, &[0, 1, 2, 4]), Return]),
                on((THEATER, "onCompletion", &[PLAYER], "V"), 5, vec![Large(0, 65), Long(1, 0), Call(STATIC, SAY, &[0, 1, 2, 4]), Return]),
                on(
                    (THEATER, "onError", &[PLAYER, "I", "I"], "Z"),
                    7,
                    vec![Large(0, 66), Long(1, 0), Call(STATIC, SAY, &[0, 1, 2, 4]), Small(0, 1), ReturnNumber(0)],
                ),
                on(
                    (THEATER, "onStop", &[], "V"),
                    4,
                    vec![Large(0, 67), Long(1, 0), Call(STATIC, SAY, &[0, 1, 2, 3]), Call(SUPER, (SCREEN, "onStop", &[], "V"), &[3]), Return],
                ),
                on(
                    (THEATER, "onStart", &[], "V"),
                    4,
                    vec![Call(SUPER, (SCREEN, "onStart", &[], "V"), &[3]), Large(0, 68), Long(1, 0), Call(STATIC, SAY, &[0, 1, 2, 3]), Return],
                ),
                // Leaving with the home button keeps the video in a small window.
                on((THEATER, "onUserLeaveHint", &[], "V"), 4, vec![Large(0, 69), Long(1, 0), Call(STATIC, SAY, &[0, 1, 2, 3]), Return]),
                on(
                    (THEATER, "onPictureInPictureModeChanged", &["Z", "Landroid/content/res/Configuration;"], "V"),
                    6,
                    vec![Large(0, 70), Widen(1, 4), Call(STATIC, SAY, &[0, 1, 2, 3]), Return],
                ),
                on(
                    (THEATER, "onDestroy", &[], "V"),
                    4,
                    vec![Large(0, 71), Long(1, 0), Call(STATIC, SAY, &[0, 1, 2, 3]), Call(SUPER, (SCREEN, "onDestroy", &[], "V"), &[3]), Return],
                ),
            ],
        },
        // What lies on top of the video, to draw on and to touch.
        Class {
            name: STAGE,
            parent: VIEW,
            also: &[],
            methods: vec![
                Code {
                    method: (STAGE, "<init>", &[CONTEXT], "V"),
                    access: 0x10001,
                    registers: 2,
                    ops: vec![Call(DIRECT, (VIEW, "<init>", &[CONTEXT], "V"), &[0, 1]), Return],
                },
                on((STAGE, "onDraw", &[CANVAS], "V"), 5, vec![Large(0, 62), Long(1, 0), Call(STATIC, SAY, &[0, 1, 2, 4]), Return]),
                on(
                    (STAGE, "onTouchEvent", &[TOUCH], "Z"),
                    5,
                    vec![
                        Call(VIRTUAL, (TOUCH, "getX", &[], "F"), &[4]),
                        Result(0),
                        Whole(1, 0),
                        Large(0, 60),
                        Call(STATIC, SAY, &[0, 1, 2, 4]),
                        Call(VIRTUAL, (TOUCH, "getY", &[], "F"), &[4]),
                        Result(0),
                        Whole(1, 0),
                        Large(0, 61),
                        Call(STATIC, SAY, &[0, 1, 2, 4]),
                        Small(0, 1),
                        ReturnNumber(0),
                    ],
                ),
            ],
        },
        // Tells Android that the app is busy, even when out of sight. It shows the
        // notification that must go with that, and hears when a button there is used.
        Class {
            name: KEEPER,
            parent: SERVICE,
            also: &[],
            methods: vec![
                begin(KEEPER, SERVICE),
                on((KEEPER, "onBind", &[INTENT], "Landroid/os/IBinder;"), 3, vec![Small(0, 0), ReturnThing(0)]),
                on(
                    (KEEPER, "onStartCommand", &[INTENT, "I", "I"], "I"),
                    10,
                    vec![
                        IfZero(7, 31),
                        Text(0, "n"),
                        Call(VIRTUAL, EXTRA, &[7, 0]),
                        ResultThing(0),
                        Cast(0, NOTE),
                        IfZero(0, 8),
                        Small(1, 1),
                        Call(VIRTUAL, (KEEPER, "startForeground", &["I", NOTE], "V"), &[6, 1, 0]),
                        Small(0, 2),
                        ReturnNumber(0),
                        // From here on, it is about a button.
                        Text(0, "do"),
                        Small(1, 0),
                        Call(VIRTUAL, NUMBER, &[7, 0, 1]),
                        Result(0),
                        Long(1, 0),
                        Small(3, 0),
                        Call(STATIC, SAY, &[0, 1, 2, 3]),
                        // Don't start again by yourself.
                        Small(0, 2),
                        ReturnNumber(0),
                    ],
                ),
            ],
        },
        // The buttons on headphones, watches and the locked screen, and other apps
        // that want to make sounds.
        Class {
            name: BUTTONS,
            parent: CALLBACK,
            also: &["Landroid/media/AudioManager$OnAudioFocusChangeListener;"],
            methods: vec![
                begin(BUTTONS, CALLBACK),
                button("onPlay", 1),
                button("onPause", 2),
                button("onSkipToNext", 3),
                button("onSkipToPrevious", 4),
                button("onStop", 5),
                on(
                    (BUTTONS, "onCustomAction", &[STRING, "Landroid/os/Bundle;"], "V"),
                    6,
                    vec![Large(0, 31), Long(1, -1), Call(STATIC, SAY, &[0, 1, 2, 4]), Return],
                ),
                on(
                    (BUTTONS, "onSeekTo", &["J"], "V"),
                    5,
                    vec![Small(0, 6), Small(1, 0), Call(STATIC, SAY, &[0, 3, 4, 1]), Return],
                ),
                on(
                    (BUTTONS, "onAudioFocusChange", &["I"], "V"),
                    6,
                    vec![Small(0, 7), Widen(1, 5), Small(3, 0), Call(STATIC, SAY, &[0, 1, 2, 3]), Return],
                ),
            ],
        },
        // Shows a reminder when its time has come, even if the app isn't running.
        // Also hears when headphones are pulled out.
        Class {
            name: BELL,
            parent: RECEIVER,
            also: &[],
            methods: vec![
                begin(BELL, RECEIVER),
                on(
                    (BELL, "onReceive", &[CONTEXT, INTENT], "V"),
                    7,
                    vec![
                        Text(0, "n"),
                        Call(VIRTUAL, EXTRA, &[6, 0]),
                        ResultThing(0),
                        Cast(0, NOTE),
                        IfZero(0, 21),
                        Text(1, "notification"),
                        Call(VIRTUAL, (CONTEXT, "getSystemService", &[STRING], OBJECT), &[5, 1]),
                        ResultThing(1),
                        Cast(1, MANAGER),
                        Text(2, "do"),
                        Small(3, 0),
                        Call(VIRTUAL, NUMBER, &[6, 2, 3]),
                        Result(2),
                        Call(VIRTUAL, (MANAGER, "notify", &["I", NOTE], "V"), &[1, 2, 0]),
                        Return,
                        Small(0, 0),
                        Long(1, 0),
                        Small(3, 0),
                        Call(STATIC, SAY, &[0, 1, 2, 3]),
                        Return,
                    ],
                ),
            ],
        },
        // Shows a web page, with its address above it.
        Class {
            name: VISIT,
            parent: SCREEN,
            also: &[],
            methods: vec![
                begin(VISIT, SCREEN),
                on(
                    (VISIT, "onCreate", &["Landroid/os/Bundle;"], "V"),
                    7,
                    vec![
                        Call(SUPER, (SCREEN, "onCreate", &["Landroid/os/Bundle;"], "V"), &[5, 6]),
                        New(0, WEB),
                        Call(DIRECT, (WEB, "<init>", &[CONTEXT], "V"), &[0, 5]),
                        Small(1, 1),
                        Call(VIRTUAL, (WEB, "setId", &["I"], "V"), &[0, 1]),
                        Call(VIRTUAL, (WEB, "getSettings", &[], SETTINGS), &[0]),
                        ResultThing(2),
                        Call(VIRTUAL, (SETTINGS, "setJavaScriptEnabled", &["Z"], "V"), &[2, 1]),
                        Call(VIRTUAL, (SETTINGS, "setDomStorageEnabled", &["Z"], "V"), &[2, 1]),
                        // It is for the web only, not for the phone's files.
                        Small(3, 0),
                        Call(VIRTUAL, (SETTINGS, "setAllowFileAccess", &["Z"], "V"), &[2, 3]),
                        Call(VIRTUAL, (SETTINGS, "setAllowContentAccess", &["Z"], "V"), &[2, 3]),
                        Call(STATIC, (JAR, "getInstance", &[], JAR), &[]),
                        ResultThing(2),
                        Call(VIRTUAL, (JAR, "setAcceptThirdPartyCookies", &[WEB, "Z"], "V"), &[2, 0, 1]),
                        New(2, GUIDE),
                        Call(DIRECT, (GUIDE, "<init>", &[], "V"), &[2]),
                        Call(VIRTUAL, (WEB, "setWebViewClient", &[CLIENT], "V"), &[0, 2]),
                        Call(VIRTUAL, (VISIT, "setContentView", &[VIEW], "V"), &[5, 0]),
                        Call(VIRTUAL, (VISIT, "getIntent", &[], INTENT), &[5]),
                        ResultThing(1),
                        Call(VIRTUAL, (INTENT, "getDataString", &[], STRING), &[1]),
                        ResultThing(1),
                        Call(VIRTUAL, (VISIT, "setTitle", &[LETTERS], "V"), &[5, 1]),
                        Call(VIRTUAL, (WEB, "loadUrl", &[STRING], "V"), &[0, 1]),
                        Return,
                    ],
                ),
                // Back to the page before, if there is one.
                on(
                    (VISIT, "onBackPressed", &[], "V"),
                    4,
                    vec![
                        Small(0, 1),
                        Call(VIRTUAL, (VISIT, "findViewById", &["I"], VIEW), &[3, 0]),
                        ResultThing(0),
                        Cast(0, WEB),
                        Call(VIRTUAL, (WEB, "canGoBack", &[], "Z"), &[0]),
                        Result(1),
                        IfZero(1, 6),
                        Call(VIRTUAL, (WEB, "goBack", &[], "V"), &[0]),
                        Return,
                        Call(VIRTUAL, (VISIT, "finish", &[], "V"), &[3]),
                        Return,
                    ],
                ),
            ],
        },
        // Says which page it is, to the person and to the program.
        Class {
            name: GUIDE,
            parent: CLIENT,
            also: &[],
            methods: vec![
                begin(GUIDE, CLIENT),
                on(
                    (GUIDE, "onPageFinished", &[WEB, STRING], "V"),
                    6,
                    vec![
                        Call(VIRTUAL, (WEB, "getContext", &[], CONTEXT), &[4]),
                        ResultThing(0),
                        Cast(0, SCREEN),
                        Call(VIRTUAL, (SCREEN, "setTitle", &[LETTERS], "V"), &[0, 5]),
                        Large(0, 33),
                        Long(1, -1),
                        Call(STATIC, SAY, &[0, 1, 2, 5]),
                        Return,
                    ],
                ),
            ],
        },
        // Hears when headphones, speakers or a car are connected.
        Class {
            name: PLUG,
            parent: "Landroid/media/AudioDeviceCallback;",
            also: &[],
            methods: vec![
                begin(PLUG, "Landroid/media/AudioDeviceCallback;"),
                on(
                    (PLUG, "onAudioDevicesAdded", &["[Landroid/media/AudioDeviceInfo;"], "V"),
                    5,
                    vec![Large(0, 35), Long(1, -1), Call(STATIC, SAY, &[0, 1, 2, 4]), Return],
                ),
            ],
        },
        // The widget on the home screen. It passes on what happens there. If the app isn't
        // running, a touch opens it, and otherwise the last picture is shown again.
        Class {
            name: FACE,
            parent: RECEIVER,
            also: &[],
            methods: vec![
                begin(FACE, RECEIVER),
                // Begins the program without a screen; see wake.peri.
                Code { method: WAKE, access: 0x109, registers: 0, ops: vec![] },
                Code {
                    method: RISE,
                    access: 9,
                    registers: 3,
                    ops: vec![
                        Text(0, "main"),
                        Call(STATIC, ("Ljava/lang/System;", "loadLibrary", &[STRING], "V"), &[0]),
                        Call(STATIC, WAKE, &[1, 2]),
                        Return,
                    ],
                },
                on(
                    (FACE, "onReceive", &[CONTEXT, INTENT], "V"),
                    11,
                    vec![
                        Ready(0),
                        IfZero(0, 11),
                        Large(0, 32),
                        Long(1, -1),
                        Call(STATIC, SAY, &[0, 1, 2, 10]),
                        Return,
                        // A button works without opening the app.
                        Text(0, "quiet"),
                        Small(1, 0),
                        Call(VIRTUAL, NUMBER, &[10, 0, 1]),
                        Result(0),
                        IfZero(0, 6),
                        Call(STATIC, RISE, &[9, 10]),
                        Return,
                        Kind(7, MAIN),
                        Text(0, "do"),
                        Small(1, 0),
                        Call(VIRTUAL, NUMBER, &[10, 0, 1]),
                        Result(0),
                        IfZero(0, 15),
                        Call(VIRTUAL, (INTENT, "setClass", &[CONTEXT, CLASS], INTENT), &[10, 9, 7]),
                        Large(0, 0x10000000),
                        Call(VIRTUAL, (INTENT, "setFlags", &["I"], INTENT), &[10, 0]),
                        Call(VIRTUAL, (CONTEXT, "startActivity", &[INTENT], "V"), &[9, 10]),
                        Return,
                        // Show the picture from before.
                        New(0, VIEWS),
                        Call(VIRTUAL, (CONTEXT, "getPackageName", &[], STRING), &[9]),
                        ResultThing(1),
                        Large(2, crate::apk::WIDGET),
                        Call(DIRECT, (VIEWS, "<init>", &[STRING, "I"], "V"), &[0, 1, 2]),
                        New(1, FILE),
                        Call(VIRTUAL, (CONTEXT, "getNoBackupFilesDir", &[], FILE), &[9]),
                        ResultThing(2),
                        Text(3, "widget.png"),
                        Call(DIRECT, (FILE, "<init>", &[FILE, STRING], "V"), &[1, 2, 3]),
                        Call(VIRTUAL, (FILE, "getPath", &[], STRING), &[1]),
                        ResultThing(1),
                        Call(STATIC, ("Landroid/graphics/BitmapFactory;", "decodeFile", &[STRING], BITMAP), &[1]),
                        ResultThing(1),
                        Large(2, 0x01020006),
                        IfZero(1, 5),
                        Call(VIRTUAL, (VIEWS, "setImageViewBitmap", &["I", BITMAP], "V"), &[0, 2, 1]),
                        New(1, INTENT),
                        Call(DIRECT, (INTENT, "<init>", &[CONTEXT, CLASS], "V"), &[1, 9, 7]),
                        Small(3, 0),
                        Large(4, 0x0C000000),
                        Call(STATIC, (LATER, "getActivity", &[CONTEXT, "I", INTENT, "I"], LATER), &[9, 3, 1, 4]),
                        ResultThing(1),
                        Call(VIRTUAL, (VIEWS, "setOnClickPendingIntent", &["I", LATER], "V"), &[0, 2, 1]),
                        Call(STATIC, (WIDGETS, "getInstance", &[CONTEXT], WIDGETS), &[9]),
                        ResultThing(1),
                        New(2, NAME),
                        Kind(3, FACE),
                        Call(DIRECT, (NAME, "<init>", &[CONTEXT, CLASS], "V"), &[2, 9, 3]),
                        Call(VIRTUAL, (WIDGETS, "updateAppWidget", &[NAME, VIEWS], "V"), &[1, 2, 0]),
                        // If it has buttons, they should work again after a restart.
                        New(1, FILE),
                        Call(VIRTUAL, (CONTEXT, "getNoBackupFilesDir", &[], FILE), &[9]),
                        ResultThing(2),
                        Text(3, "widget.quiet"),
                        Call(DIRECT, (FILE, "<init>", &[FILE, STRING], "V"), &[1, 2, 3]),
                        Call(VIRTUAL, (FILE, "exists", &[], "Z"), &[1]),
                        Result(1),
                        IfZero(1, 5),
                        Call(STATIC, RISE, &[9, 10]),
                        Return,
                    ],
                ),
            ],
        },
        // Hears how installing an app is going.
        Class {
            name: ANSWER,
            parent: RECEIVER,
            also: &[],
            methods: vec![
                begin(ANSWER, RECEIVER),
                on(
                    (ANSWER, "onReceive", &[CONTEXT, INTENT], "V"),
                    7,
                    vec![Large(0, 22), Long(1, -1), Call(STATIC, SAY, &[0, 1, 2, 6]), Return],
                ),
            ],
        },
        // Something for the phone's keyboard to type into. Nobody sees it; it only
        // passes on what is typed, as plain letters without suggestions.
        Class {
            name: TYPIST,
            parent: VIEW,
            also: &[],
            methods: vec![
                Code {
                    method: (TYPIST, "<init>", &[CONTEXT], "V"),
                    access: 0x10001,
                    registers: 2,
                    ops: vec![Call(DIRECT, (VIEW, "<init>", &[CONTEXT], "V"), &[0, 1]), Return],
                },
                on((TYPIST, "onCheckIsTextEditor", &[], "Z"), 2, vec![Small(0, 1), ReturnNumber(0)]),
                on(
                    (TYPIST, "onCreateInputConnection", &[EDITOR], "Landroid/view/inputmethod/InputConnection;"),
                    5,
                    vec![
                        Large(0, 0x80091),
                        Put(0, 4, (EDITOR, "I", "inputType")),
                        Large(0, 0x12000001),
                        Put(0, 4, (EDITOR, "I", "imeOptions")),
                        New(0, WIRE),
                        Small(1, 0),
                        Call(DIRECT, (WIRE, "<init>", &[VIEW, "Z"], "V"), &[0, 3, 1]),
                        ReturnThing(0),
                    ],
                ),
            ],
        },
        Class {
            name: WIRE,
            parent: BASE,
            also: &[],
            methods: vec![
                Code {
                    method: (WIRE, "<init>", &[VIEW, "Z"], "V"),
                    access: 0x10001,
                    registers: 3,
                    ops: vec![Call(DIRECT, (BASE, "<init>", &[VIEW, "Z"], "V"), &[0, 1, 2]), Return],
                },
                typed("commitText", 10),
                typed("setComposingText", 11),
                on(
                    (WIRE, "finishComposingText", &[], "Z"),
                    5,
                    vec![Large(0, 12), Long(1, 0), Small(3, 0), Call(STATIC, SAY, &[0, 1, 2, 3]), Small(0, 1), ReturnNumber(0)],
                ),
                erased("deleteSurroundingText"),
                erased("deleteSurroundingTextInCodePoints"),
                on(
                    (WIRE, "sendKeyEvent", &["Landroid/view/KeyEvent;"], "Z"),
                    5,
                    vec![Large(0, 14), Long(1, 0), Call(STATIC, SAY, &[0, 1, 2, 4]), Small(0, 1), ReturnNumber(0)],
                ),
            ],
        },
    ]
}

/// How a method's values are summed up in one text: J and D are long.
fn shorty(m: &Method) -> String {
    let one = |t: &str| if t.starts_with(['L', '[']) { 'L' } else { t.chars().next().unwrap() };
    std::iter::once(m.3).chain(m.2.iter().copied()).map(one).collect()
}

/// The methods must know which registers they take.
fn size(takes: &[&str]) -> u16 {
    takes.iter().map(|t| if *t == "J" { 2 } else { 1 }).sum()
}

/// All lists in the file are sorted, and refer to each other by position.
struct Lists {
    texts: Vec<String>,
    types: Vec<String>,
    kinds: Vec<(usize, Vec<usize>)>,
    methods: Vec<(usize, usize, usize)>,
    fields: Vec<(usize, usize, usize)>,
}

impl Lists {
    fn text(&self, t: &str) -> usize {
        self.texts.iter().position(|x| x == t).unwrap()
    }
    fn class(&self, t: &str) -> usize {
        self.types.iter().position(|x| x == t).unwrap()
    }
    fn kind(&self, m: &Method) -> (usize, Vec<usize>) {
        (self.class(m.3), m.2.iter().map(|t| self.class(t)).collect())
    }
    fn method(&self, m: &Method) -> usize {
        let kind = self.kind(m);
        let kind = self.kinds.iter().position(|k| *k == kind).unwrap();
        let wanted = (self.class(m.0), self.text(m.1), kind);
        self.methods.iter().position(|x| *x == wanted).unwrap()
    }

    fn field(&self, f: &Field) -> usize {
        let wanted = (self.class(f.0), self.text(f.2), self.class(f.1));
        self.fields.iter().position(|x| *x == wanted).unwrap()
    }

    fn new(all: &[Class]) -> Lists {
        let mut methods: Vec<Method> = vec![];
        let mut fields: Vec<Field> = vec![READY];
        let mut texts: BTreeSet<String> = BTreeSet::new();
        let mut types: BTreeSet<String> = BTreeSet::new();
        for c in all {
            types.extend([c.name, c.parent].iter().chain(c.also).map(|t| t.to_string()));
            for m in &c.methods {
                methods.push(m.method);
                for op in &m.ops {
                    match op {
                        Call(_, m, _) => methods.push(*m),
                        Text(_, t) => drop(texts.insert(t.to_string())),
                        Cast(_, t) | New(_, t) | Kind(_, t) => drop(types.insert(t.to_string())),
                        Put(_, _, f) => fields.push(*f),
                        _ => {}
                    }
                }
            }
        }
        for m in &methods {
            texts.extend([m.1.to_string(), shorty(m)]);
            types.extend([m.0, m.3].iter().chain(m.2).map(|t| t.to_string()));
        }
        for f in &fields {
            texts.insert(f.2.to_string());
            types.extend([f.0, f.1].map(String::from));
        }
        texts.extend(types.iter().cloned());
        let mut l = Lists { texts: texts.into_iter().collect(), types: types.into_iter().collect(), kinds: vec![], methods: vec![], fields: vec![] };
        let kinds: BTreeSet<_> = methods.iter().map(|m| l.kind(m)).collect();
        l.kinds = kinds.into_iter().collect();
        let sorted: BTreeSet<_> = methods
            .iter()
            .map(|m| (l.class(m.0), l.text(m.1), l.kinds.iter().position(|k| *k == l.kind(m)).unwrap()))
            .collect();
        l.methods = sorted.into_iter().collect();
        let sorted: BTreeSet<_> = fields.iter().map(|f| (l.class(f.0), l.text(f.2), l.class(f.1))).collect();
        l.fields = sorted.into_iter().collect();
        l
    }
}

fn units(ops: &[Op], l: &Lists) -> Vec<u16> {
    let mut out: Vec<u16> = vec![];
    let one = |op: u8, r: u8| op as u16 | (r as u16) << 8;
    for op in ops {
        match op {
            Return => out.push(0x0E),
            ReturnNumber(r) => out.push(one(0x0F, *r)),
            ReturnThing(r) => out.push(one(0x11, *r)),
            // Four bits, so from -8 to 7.
            Small(r, n) => out.push(one(0x12, r | (*n as u8) << 4)),
            Long(r, n) => out.extend([one(0x16, *r), *n as u16]),
            Widen(r, from) => out.push(one(0x81, r | from << 4)),
            Whole(r, from) => out.push(one(0x88, r | from << 4)),
            Text(r, t) => out.extend([one(0x1A, *r), l.text(t) as u16]),
            Kind(r, t) => out.extend([one(0x1C, *r), l.class(t) as u16]),
            Cast(r, t) => out.extend([one(0x1F, *r), l.class(t) as u16]),
            IfZero(r, far) => out.extend([one(0x38, *r), *far as u16]),
            Ready(r) => out.extend([one(0x63, *r), l.field(&READY) as u16]),
            Large(r, n) => out.extend([one(0x14, *r), *n as u16, (n >> 16) as u16]),
            Put(r, of, field) => out.extend([one(0x59, r | of << 4), l.field(field) as u16]),
            New(r, t) => out.extend([one(0x22, *r), l.class(t) as u16]),
            Result(r) => out.push(one(0x0A, *r)),
            ResultThing(r) => out.push(one(0x0C, *r)),
            Call(how, m, with) => {
                let packed = with.iter().enumerate().fold(0u16, |sum, (i, r)| sum | (*r as u16) << (i * 4));
                out.extend([one(*how, (with.len() as u8) << 4), l.method(m) as u16, packed]);
            }
        }
    }
    out
}

/// Small numbers take one byte; bigger ones take more.
fn number(out: &mut Vec<u8>, mut n: usize) {
    while n >= 128 {
        out.push(n as u8 | 128);
        n >>= 7;
    }
    out.push(n as u8);
}

/// The finished file, called classes.dex in an app.
pub fn file() -> Vec<u8> {
    let all = classes();
    let l = Lists::new(&all);
    let sizes = [l.texts.len() * 4, l.types.len() * 4, l.kinds.len() * 12, l.fields.len() * 8, l.methods.len() * 8, all.len() * 32];
    let counts = [l.texts.len(), l.types.len(), l.kinds.len(), l.fields.len(), l.methods.len(), all.len()];
    let mut at = 0x70;
    let mut map: Vec<(u16, usize, usize)> = vec![(0, 1, 0)];
    let mut places = vec![];
    for i in 0..6 {
        places.push(at);
        map.push((i as u16 + 1, counts[i], at));
        at += sizes[i];
    }
    let data_at = at;
    let mut data: Vec<u8> = vec![];
    let four = |out: &mut Vec<u8>, n: usize| out.extend((n as u32).to_le_bytes());
    let even = |out: &mut Vec<u8>| out.resize(out.len().next_multiple_of(4), 0);

    // Lists of types: what methods take, and what classes also are.
    let mut lists: Vec<(Vec<usize>, usize)> = vec![];
    let wanted = l.kinds.iter().map(|k| k.1.clone());
    for list in wanted.chain(all.iter().map(|c| c.also.iter().map(|t| l.class(t)).collect())) {
        if !list.is_empty() && !lists.iter().any(|x| x.0 == list) {
            even(&mut data);
            lists.push((list.clone(), data_at + data.len()));
            four(&mut data, list.len());
            data.extend(list.iter().flat_map(|t| (*t as u16).to_le_bytes()));
        }
    }
    let list_at = |list: &[usize]| lists.iter().find(|x| x.0 == list).map_or(0, |x| x.1);
    map.push((0x1001, lists.len(), data_at));

    even(&mut data);
    let mut codes = vec![];
    let codes_at = data_at + data.len();
    for m in all.iter().flat_map(|c| &c.methods) {
        if m.ops.is_empty() {
            codes.push(0);
            continue;
        }
        even(&mut data);
        codes.push(data_at + data.len());
        let ins = size(m.method.2) + (m.access & 8 == 0) as u16;
        let outs = m.ops.iter().map(|op| if let Call(_, _, with) = op { with.len() as u16 } else { 0 }).max().unwrap();
        for n in [m.registers, ins, outs, 0] {
            data.extend(n.to_le_bytes());
        }
        let units = units(&m.ops, &l);
        four(&mut data, 0);
        four(&mut data, units.len());
        data.extend(units.iter().flat_map(|u| u.to_le_bytes()));
    }
    map.push((0x2001, codes.iter().filter(|c| **c > 0).count(), codes_at));

    let mut text_places = vec![];
    map.push((0x2002, l.texts.len(), data_at + data.len()));
    for t in &l.texts {
        text_places.push(data_at + data.len());
        number(&mut data, t.len());
        data.extend(t.as_bytes());
        data.push(0);
    }

    let mut class_places = vec![];
    map.push((0x2000, all.len(), data_at + data.len()));
    let mut codes = codes.into_iter();
    for c in &all {
        class_places.push(data_at + data.len());
        let mut methods: Vec<_> = c.methods.iter().map(|m| (l.method(&m.method), m.access, codes.next().unwrap())).collect();
        methods.sort();
        // Static methods and the one that begins a new thing come first.
        let (direct, others): (Vec<_>, Vec<_>) = methods.into_iter().partition(|m| m.1 & 0x10008 != 0);
        let fields = (c.name == MAIN) as usize;
        for n in [fields, 0, direct.len(), others.len()] {
            number(&mut data, n);
        }
        if fields == 1 {
            number(&mut data, l.field(&READY));
            number(&mut data, 9);
        }
        for list in [direct, others] {
            let mut before = 0;
            for (n, access, code) in list {
                number(&mut data, n - before);
                number(&mut data, access as usize);
                number(&mut data, code);
                before = n;
            }
        }
    }

    even(&mut data);
    let map_at = data_at + data.len();
    map.push((0x1000, 1, map_at));
    four(&mut data, map.len());
    for (kind, count, at) in &map {
        data.extend(kind.to_le_bytes());
        data.extend([0, 0]);
        four(&mut data, *count);
        four(&mut data, *at);
    }

    let mut out: Vec<u8> = vec![];
    let whole = data_at + data.len();
    for n in [whole, 0x70, 0x12345678, 0, 0, map_at] {
        four(&mut out, n);
    }
    for i in 0..6 {
        four(&mut out, counts[i]);
        four(&mut out, places[i]);
    }
    four(&mut out, data.len());
    four(&mut out, data_at);
    for at in text_places {
        four(&mut out, at);
    }
    for t in &l.types {
        four(&mut out, l.text(t));
    }
    for (gives, takes) in &l.kinds {
        let short: String = std::iter::once(gives)
            .chain(takes)
            .map(|t| if l.types[*t].starts_with(['L', '[']) { 'L' } else { l.types[*t].chars().next().unwrap() })
            .collect();
        four(&mut out, l.text(&short));
        four(&mut out, *gives);
        four(&mut out, list_at(takes));
    }
    for (class, name, kind) in &l.fields {
        out.extend([*class as u16, *kind as u16].iter().flat_map(|n| n.to_le_bytes()));
        four(&mut out, *name);
    }
    for (class, name, kind) in &l.methods {
        out.extend([*class as u16, *kind as u16].iter().flat_map(|n| n.to_le_bytes()));
        four(&mut out, *name);
    }
    for (c, data) in all.iter().zip(class_places) {
        let also: Vec<usize> = c.also.iter().map(|t| l.class(t)).collect();
        for n in [l.class(c.name), 1, l.class(c.parent), list_at(&also), u32::MAX as usize, 0, data, 0] {
            four(&mut out, n);
        }
    }
    out.extend(&data);

    let mut file = b"dex\n035\0".to_vec();
    let print = sha1(&out);
    let rest = [&print[..], &out].concat();
    let (mut a, mut b) = (1u32, 0u32);
    for byte in &rest {
        a = (a + *byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    file.extend((b << 16 | a).to_le_bytes());
    file.extend(rest);
    file
}

/// An old kind of fingerprint, which this kind of file still has.
fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h = [0x67452301u32, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut all = data.to_vec();
    all.push(128);
    while all.len() % 64 != 56 {
        all.push(0);
    }
    all.extend((data.len() as u64 * 8).to_be_bytes());
    for block in all.chunks(64) {
        let mut w: Vec<u32> = block.chunks(4).map(|b| u32::from_be_bytes(b.try_into().unwrap())).collect();
        for i in 16..80 {
            w.push((w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1));
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, w) in w.iter().enumerate() {
            let (f, k) = match i / 20 {
                0 => (b & c | !b & d, 0x5A827999),
                1 => (b ^ c ^ d, 0x6ED9EBA1),
                2 => (b & c | b & d | c & d, 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6u32),
            };
            let next = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*w);
            (e, d, c, b, a) = (d, c, b.rotate_left(30), a, next);
        }
        for (h, n) in h.iter_mut().zip([a, b, c, d, e]) {
            *h = h.wrapping_add(n);
        }
    }
    let mut out = [0; 20];
    for (to, n) in out.chunks_mut(4).zip(h) {
        to.copy_from_slice(&n.to_be_bytes());
    }
    out
}

#[test]
fn known_file() {
    assert_eq!(sha1(b"abc")[..4], [0xA9, 0x99, 0x3E, 0x36]);
    let file = file();
    let four = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
    assert!(file.starts_with(b"dex\n035\0") && four(32) == file.len() && four(96) == 17);
    // To look at it with Android's own tools.
    if let Ok(to) = std::env::var("WRITE_CLASSES") {
        std::fs::write(to, &file).unwrap();
    }
}
