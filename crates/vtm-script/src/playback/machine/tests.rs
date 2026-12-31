//! Small hand-made classes; the player's own scripts are covered by the game's data tests.

use super::*;

/// Puts a class file together.
struct Maker {
    pool: Vec<u8>,
    count: u16,
    methods: Vec<u8>,
    made: u16,
    fields: Vec<u8>,
    held: u16,
}

impl Maker {
    fn new() -> Self {
        Self {
            pool: Vec::new(),
            count: 1,
            methods: Vec::new(),
            made: 0,
            fields: Vec::new(),
            held: 0,
        }
    }

    fn add(&mut self, tag: u8, body: &[u8]) -> u16 {
        self.pool.push(tag);
        self.pool.extend_from_slice(body);
        self.count += 1;
        self.count - 1
    }

    fn name(&mut self, s: &str) -> u16 {
        let mut body = (s.len() as u16).to_be_bytes().to_vec();
        body.extend_from_slice(s.as_bytes());
        self.add(1, &body)
    }

    fn class(&mut self, s: &str) -> u16 {
        let n = self.name(s);
        self.add(7, &n.to_be_bytes())
    }

    fn string(&mut self, s: &str) -> u16 {
        let n = self.name(s);
        self.add(8, &n.to_be_bytes())
    }

    fn float(&mut self, v: f32) -> u16 {
        self.add(4, &v.to_be_bytes())
    }

    fn member(&mut self, tag: u8, class: &str, name: &str, kind: &str) -> u16 {
        let class = self.class(class);
        let (name, kind) = (self.name(name), self.name(kind));
        let named = self.add(12, &[name.to_be_bytes(), kind.to_be_bytes()].concat());
        self.add(tag, &[class.to_be_bytes(), named.to_be_bytes()].concat())
    }

    fn field(&mut self, name: &str, kind: &str) {
        let (name, kind) = (self.name(name), self.name(kind));
        for v in [1, name, kind, 0] {
            self.fields.extend_from_slice(&v.to_be_bytes());
        }
        self.held += 1;
    }

    fn method(&mut self, access: u16, name: &str, kind: &str, code: &[u8], handler: &[u16]) {
        let (name, kind) = (self.name(name), self.name(kind));
        let native = access & 0x100 != 0;
        for v in [access, name, kind, u16::from(!native)] {
            self.methods.extend_from_slice(&v.to_be_bytes());
        }
        self.made += 1;
        if native {
            return;
        }
        let tag = self.name("Code");
        let mut body = [8_u16.to_be_bytes(), 8_u16.to_be_bytes()].concat();
        body.extend_from_slice(&(code.len() as u32).to_be_bytes());
        body.extend_from_slice(code);
        body.extend_from_slice(&((handler.len() / 3) as u16).to_be_bytes());
        for h in handler.chunks(3) {
            for v in [h[0], h[1], h[2], 0] {
                body.extend_from_slice(&v.to_be_bytes());
            }
        }
        body.extend_from_slice(&0_u16.to_be_bytes());
        self.methods.extend_from_slice(&tag.to_be_bytes());
        self.methods
            .extend_from_slice(&(body.len() as u32).to_be_bytes());
        self.methods.extend_from_slice(&body);
    }

    fn finish(mut self, name: &str, parent: &str) -> Vec<u8> {
        let (this, parent) = (self.class(name), self.class(parent));
        let mut out = 0xCAFE_BABE_u32.to_be_bytes().to_vec();
        out.extend_from_slice(&45_u32.to_be_bytes());
        out.extend_from_slice(&self.count.to_be_bytes());
        out.extend_from_slice(&self.pool);
        for v in [1, this, parent, 0, self.held] {
            out.extend_from_slice(&v.to_be_bytes());
        }
        out.extend_from_slice(&self.fields);
        out.extend_from_slice(&self.made.to_be_bytes());
        out.extend_from_slice(&self.methods);
        out.extend_from_slice(&0_u16.to_be_bytes());
        out
    }
}

#[derive(Default)]
struct Notes(Vec<String>);

impl World for Notes {
    fn call(&mut self, call: &Call<'_>) -> Value {
        self.0.push(format!(
            "{}.{}#{} {:?}",
            call.class,
            call.name,
            call.guid(),
            call.args
        ));
        match call.name {
            "Answer" => Value::Int(7),
            _ => Value::Null,
        }
    }
}

fn machine(classes: Vec<(&'static str, Vec<u8>)>) -> Machine {
    Machine::new(
        Box::new(move |name| {
            classes
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, b)| b.clone())
        }),
        3,
    )
}

fn hi(v: u16) -> [u8; 2] {
    v.to_be_bytes()
}

/// A wrapper with a `guid` field and one call into the game.
fn thing() -> Vec<u8> {
    let mut m = Maker::new();
    m.field("guid", "I");
    let guid = hi(m.member(9, "Thing", "guid", "I"));
    m.method(
        1,
        "<init>",
        "(I)V",
        &[0x2a, 0x1b, 0xb5, guid[0], guid[1], 0xb1],
        &[],
    );
    m.method(0x101, "Play", "(IZF)I", &[], &[]);
    m.finish("Thing", "java/lang/Object")
}

#[test]
fn a_scene_plays_the_motion_of_each_line() {
    // convreached(line): switch(line) { case 0: who.Play(141, false, 30); case 1: who.Play(144, false, 30) }
    let mut m = Maker::new();
    m.field("who", "LThing;");
    let who = hi(m.member(9, "Scene", "who", "LThing;"));
    let play = hi(m.member(10, "Thing", "Play", "(IZF)I"));
    let made = hi(m.member(10, "Thing", "<init>", "(I)V"));
    let class = hi(m.class("Thing"));
    let speed = m.float(30.0) as u8;
    m.method(
        1,
        "<init>",
        "(LThing;)V",
        &[0x2a, 0x2b, 0xb5, who[0], who[1], 0xb1],
        &[],
    );
    let line = |motion: u8| {
        vec![
            0x2a, 0xb4, who[0], who[1], 0x11, 0, motion, 0x03, 0x12, speed, 0xb6, play[0], play[1],
            0x57, 0xb1,
        ]
    };
    // The switch begins at byte 1, so its table begins at byte 4; its jumps count from byte 1.
    let mut code = vec![0x1b, 0xaa, 0, 0];
    for v in [53_i32, 0, 1, 23, 38] {
        code.extend_from_slice(&v.to_be_bytes());
    }
    code.extend(line(141));
    code.extend(line(116));
    // The default: a fresh wrapper around thing 9 that is told as well.
    code.extend([
        0xbb, class[0], class[1], 0x59, 0x10, 9, 0xb7, made[0], made[1],
    ]);
    code.extend([0x03, 0x03, 0x0b, 0xb6, play[0], play[1], 0x57, 0xb1]);
    m.method(1, "convreached", "(I)V", &code, &[]);
    let scene = m.finish("Scene", "java/lang/Object");
    let mut machine = machine(vec![("Scene", scene), ("Thing", thing())]);
    let mut world = Notes::default();
    let who = machine
        .make(&mut world, "Thing", vec![Value::Int(48)])
        .unwrap();
    assert_eq!(who.guid(), 48);
    assert_eq!(machine.wants("Scene").unwrap(), ["LThing;"]);
    let scene = machine
        .make(&mut world, "Scene", vec![Value::Object(who)])
        .unwrap();
    for line in [0, 1, 5] {
        machine
            .tell(
                &mut world,
                &scene,
                "convreached",
                "(I)V",
                &[Value::Int(line)],
            )
            .unwrap()
            .unwrap();
    }
    assert_eq!(
        world.0,
        [
            "Thing.Play#48 [Int(141), Int(0), Float(30.0)]",
            "Thing.Play#48 [Int(116), Int(0), Float(30.0)]",
            "Thing.Play#9 [Int(0), Int(0), Float(0.0)]",
        ]
    );
    assert!(
        machine
            .tell(&mut world, &scene, "timer", "(I)V", &[Value::Int(0)])
            .unwrap()
            .is_none()
    );
}

#[test]
fn missing_people_are_passed_over_and_endless_scripts_stop() {
    let mut m = Maker::new();
    let play = hi(m.member(10, "Thing", "Play", "(IZF)I"));
    let say = hi(m.member(10, "Scene", "Say", "(Ljava/lang/String;)V"));
    let word = m.string("done") as u8;
    // null.Play(0, 0, 0); Say("done")
    m.method(
        9,
        "quiet",
        "()V",
        &[
            0x01, 0x03, 0x03, 0x0b, 0xb6, play[0], play[1], 0x57, 0x12, word, 0xb8, say[0], say[1],
            0xb1,
        ],
        &[],
    );
    m.method(9, "endless", "()V", &[0xa7, 0, 0], &[]);
    // A division by nothing is caught by the script itself.
    m.method(
        9,
        "caught",
        "()I",
        &[0x04, 0x03, 0x6c, 0xac, 0x57, 0x08, 0xac],
        &[0, 4, 4],
    );
    m.method(9, "odd", "()V", &[0xfe], &[]);
    m.method(0x109, "Say", "(Ljava/lang/String;)V", &[], &[]);
    let scene = m.finish("Scene", "java/lang/Object");
    let mut machine = machine(vec![("Scene", scene)]);
    let mut world = Notes::default();
    let mut run = |name: &str, kind: &str, world: &mut Notes| {
        let class = machine.class("Scene").unwrap();
        let method = class.method(name, kind).unwrap().clone();
        machine.budget = 1000;
        machine.run(world, &class, &method, Vec::new(), 0)
    };
    run("quiet", "()V", &mut world).unwrap();
    assert_eq!(world.0, ["Scene.Say#0 [Text(\"done\")]"]);
    assert_eq!(
        run("endless", "()V", &mut world).unwrap_err(),
        Fault::TooLong
    );
    assert_eq!(run("caught", "()I", &mut world).unwrap().int(), 5);
    assert_eq!(
        run("odd", "()V", &mut world).unwrap_err(),
        Fault::Unknown(0xfe)
    );
    let class = Class::parse(&{
        let mut m = Maker::new();
        let word = m.string("28_1_Test") as u8;
        m.method(1, "start", "(II)V", &[0x12, word, 0x57, 0xb1], &[]);
        m.method(1, "other", "(II)V", &[0xb1], &[]);
        m.finish("Scene", "java/lang/Object")
    })
    .unwrap();
    let found: Vec<_> = class.mentions("28_1_TEST").map(|m| &*m.name).collect();
    assert_eq!(found, ["start"]);
}

#[test]
fn numbers_and_types_follow_java() {
    assert_eq!(arguments("(I[FLjava/lang/String;[LThing;Z)V").len(), 5);
    assert_eq!(arguments("(I[FLjava/lang/String;)V")[1], "[F");
    assert_eq!(returned("(I)F"), "F");
    assert_eq!(sum(3, &Value::Int(-7), &Value::Int(2)).unwrap().int(), -3);
    assert_eq!(sum(4, &Value::Int(-7), &Value::Int(2)).unwrap().int(), -1);
    assert!(
        (sum(3, &Value::Float(1.0), &Value::Float(4.0))
            .unwrap()
            .float()
            - 0.25)
            .abs()
            < 1e-6
    );
    assert_eq!(bits(2, &Value::Int(-1), &Value::Int(28)).int(), 15);
    assert_eq!(bits(3, &Value::Int(12), &Value::Int(6)).int(), 4);
}

/// Keeps scripts from starting a talk of their own accord.
#[derive(Default)]
struct Keeper {
    held: Vec<String>,
    said: usize,
}

impl World for Keeper {
    fn call(&mut self, _: &Call<'_>) -> Value {
        self.said += 1;
        Value::Null
    }

    fn passes(&mut self, class: &Class, method: &Method) -> bool {
        let held = &*method.name == "talk";
        if held {
            self.held.push(format!("{}.{}", class.name, method.name));
        }
        held
    }
}

#[test]
fn a_script_can_be_kept_from_calling_one_of_its_own_methods() {
    let mut m = Maker::new();
    let say = hi(m.member(10, "Scene", "Say", "()V"));
    let talk = hi(m.member(10, "Scene", "talk", "()V"));
    m.method(0x109, "Say", "()V", &[], &[]);
    m.method(9, "talk", "()V", &[0xb8, say[0], say[1], 0xb1], &[]);
    // talk(); Say()
    let code = [0xb8, talk[0], talk[1], 0xb8, say[0], say[1], 0xb1];
    m.method(9, "beginscene", "()V", &code, &[]);
    m.method(1, "<init>", "()V", &[0xb1], &[]);
    let scene = m.finish("Scene", "java/lang/Object");
    let mut machine = machine(vec![("Scene", scene)]);
    let mut world = Keeper::default();
    let scene = machine.make(&mut world, "Scene", vec![]).unwrap();
    let mut tell = |world: &mut Keeper, name| {
        machine
            .tell(world, &scene, name, "()V", &[])
            .unwrap()
            .unwrap();
    };
    tell(&mut world, "beginscene");
    assert_eq!(
        (world.held.as_slice(), world.said),
        (&["Scene.talk".to_string()][..], 1)
    );
    // Asked for from outside, the same method runs.
    tell(&mut world, "talk");
    assert_eq!((world.held.len(), world.said), (1, 2));
}
