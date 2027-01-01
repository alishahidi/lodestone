use std::sync::Mutex;

use lodestone_domain::walk::{StepKind, WalkState, WalkStep};
use lodestone_domain::{Project, ProjectSettings, ProjectStatus, Task, TaskStatus};
use lodestone_store::{NewProject, NewTask};

use super::*;

/// A desktop that only keeps what it is told.
#[derive(Default)]
struct StandIn {
    shown: Mutex<Vec<Note>>,
    is_broken: bool,
}

impl Desktop for StandIn {
    fn is_there(&self) -> bool {
        !self.is_broken
    }
    fn show(&self, note: &Note) -> Result<(), String> {
        self.shown.lock().unwrap().push(note.clone());
        match self.is_broken {
            true => Err("Nobody is there.".into()),
            false => Ok(()),
        }
    }
}

struct Setup {
    store: Store,
    desktop: Arc<StandIn>,
    notifier: Notifier,
    project: Project,
    now: Instant,
    _dir: tempfile::TempDir,
}

impl Setup {
    /// A project that is worked on. Lodestone has run before, and nothing is new.
    async fn new() -> Self {
        Self::with(StandIn::default()).await
    }

    async fn with(desktop: StandIn) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("test.db")).await.unwrap();
        let workspace = store.create_workspace("Acme", "").await.unwrap();
        let project = add(&store, &workspace.id, "billing-api").await;
        let desktop = Arc::new(desktop);
        let mut setup = Self {
            notifier: Notifier::new(store.clone(), SharedDesktop(desktop.clone())),
            store,
            desktop,
            project,
            now: Instant::now(),
            _dir: dir,
        };
        setup.look(false).await;
        setup
    }

    async fn look(&mut self, is_focused: bool) {
        self.notifier.look(self.now, is_focused).await.unwrap();
    }

    /// Lets time go by, with a look every two seconds.
    async fn later(&mut self) -> Vec<Note> {
        for _ in 0..4 {
            self.look(false).await;
            self.now += LOOK_EVERY;
        }
        std::mem::take(&mut *self.desktop.shown.lock().unwrap())
    }

    /// As after a restart.
    fn restart(&mut self) {
        let desktop = SharedDesktop(self.desktop.clone());
        self.notifier = Notifier::new(self.store.clone(), desktop);
    }

    async fn stuck(&self) -> Task {
        stuck(&self.store, &self.project).await
    }

    async fn ends(&self, project: &Project, to: ProjectStatus, why: Option<&str>) {
        for (to, why) in [(ProjectStatus::Running, None), (to, why)] {
            let set = self.store.set_project_status(&project.id, to, why);
            set.await.unwrap();
        }
    }
}

async fn add(store: &Store, workspace_id: &str, name: &str) -> Project {
    let new = NewProject {
        workspace_id: workspace_id.into(),
        name: name.into(),
        root_path: format!("/nowhere/{workspace_id}/{name}"),
        stack_hint: String::new(),
        settings: ProjectSettings::default(),
    };
    store.create_project(&new).await.unwrap()
}

/// A task that needs a person, with a reason that is nobody else's business.
async fn stuck(store: &Store, project: &Project) -> Task {
    let new = NewTask {
        project_id: project.id.clone(),
        title: "Pay the secret supplier".into(),
        ..Default::default()
    };
    let task = store.create_task(&new).await.unwrap();
    again(store, &task).await
}

async fn again(store: &Store, task: &Task) -> Task {
    use TaskStatus::{InProgress, NeedsHuman, Ready};
    for to in [Ready, InProgress] {
        store.set_task_status(&task.id, to, None).await.unwrap();
    }
    let why = Some("The secret supplier is unknown.");
    let set = store.set_task_status(&task.id, NeedsHuman, why);
    set.await.unwrap()
}

#[tokio::test]
async fn a_task_that_needs_the_user_is_told_once_and_without_details() {
    let mut t = Setup::new().await;
    assert_eq!(t.later().await, []);
    let task = t.stuck().await;
    let project = &t.project.id;
    let expected = Note {
        title: format!("{} needs you", task.key),
        body: String::new(),
        place: format!("/p/{project}/board?task={}", task.id),
    };
    assert_eq!(t.later().await, [expected]);
    assert_eq!(t.later().await, []);
    t.restart();
    assert_eq!(t.later().await, [], "nor after a restart");
    again(&t.store, &task).await;
    assert_eq!(t.later().await.len(), 1, "it needs the user once more");
}

#[tokio::test]
async fn a_request_that_waits_is_told_once_and_opens() {
    let mut t = Setup::new().await;
    assert_eq!(t.later().await, []);
    let project = t.project.id.clone();
    let steps = vec![WalkStep::new(StepKind::Test, "")];
    let made = t.store.add_walk(&project, "Test the secret", steps, None);
    let mut walk = made.await.unwrap();
    walk.state = WalkState::NeedsYou;
    t.store.keep_walk(&mut walk).await.unwrap();
    let expected = Note {
        title: "A request needs you".into(),
        body: String::new(),
        place: format!("/p/{project}/request/{}", walk.id),
    };
    assert_eq!(t.later().await, [expected]);
    // Something else of it changed, and it still waits at the same place.
    t.store.keep_walk(&mut walk).await.unwrap();
    assert_eq!(t.later().await, []);
}

#[tokio::test]
async fn what_happens_within_five_seconds_comes_together() {
    let mut t = Setup::new().await;
    t.stuck().await;
    t.look(false).await;
    t.now += Duration::from_secs(4);
    t.stuck().await;
    t.stuck().await;
    t.look(false).await;
    assert!(t.desktop.shown.lock().unwrap().is_empty(), "not yet");
    t.now += Duration::from_secs(1);
    let notes = t.later().await;
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].title, "3 tasks need you");
    assert_eq!(
        notes[0].place,
        format!("/w/{}/live", t.project.workspace_id)
    );
}

#[tokio::test]
async fn different_things_are_named_and_no_project_is() {
    let mut t = Setup::new().await;
    let other = t.store.create_workspace("Side", "").await.unwrap();
    let web = add(&t.store, &other.id, "web-app").await;
    let task = t.stuck().await;
    let why = Some("The guard of web-app is not proved.");
    t.ends(&web, ProjectStatus::Paused, why).await;
    t.ends(&t.project, ProjectStatus::Completed, None).await;
    let expected = Note {
        title: format!("{} needs you", task.key),
        body: "A plan is finished. Work stopped.".into(),
        place: "/workspaces".into(),
    };
    assert_eq!(t.later().await, [expected]);
}

#[tokio::test]
async fn an_end_opens_its_project() {
    let mut t = Setup::new().await;
    let id = t.project.id.clone();
    let why = Some("80% of today's budget is used.");
    t.ends(&t.project, ProjectStatus::Paused, why).await;
    let notes = t.later().await;
    assert_eq!(notes[0].title, "Work stopped");
    assert_eq!(notes[0].place, format!("/p/{id}"));
    t.ends(&t.project, ProjectStatus::Completed, None).await;
    let notes = t.later().await;
    assert_eq!(notes[0].title, "A plan is finished");
    assert_eq!(notes[0].place, format!("/p/{id}/plan"));
    let draft = ProjectStatus::Draft;
    t.store.set_project_status(&id, draft, None).await.unwrap();
    t.ends(&t.project, ProjectStatus::Paused, None).await;
    assert_eq!(t.later().await, [], "the user paused it");
}

#[tokio::test]
async fn nothing_is_told_while_the_window_is_focused_nor_later() {
    let mut t = Setup::new().await;
    t.stuck().await;
    t.look(true).await;
    assert_eq!(t.later().await, []);
    // The user comes to the window before it was told.
    t.stuck().await;
    t.look(false).await;
    t.now += LOOK_EVERY;
    t.look(true).await;
    assert_eq!(t.later().await, []);
}

#[tokio::test]
async fn nothing_is_told_while_the_switch_is_off_nor_later() {
    let mut t = Setup::new().await;
    set_on(&t.store, false).await.unwrap();
    t.stuck().await;
    assert_eq!(t.later().await, []);
    set_on(&t.store, true).await.unwrap();
    assert_eq!(t.later().await, []);
    t.stuck().await;
    assert_eq!(t.later().await.len(), 1);
}

#[tokio::test]
async fn what_the_user_solves_meanwhile_is_not_told() {
    let mut t = Setup::new().await;
    let task = t.stuck().await;
    t.look(false).await;
    let ready = TaskStatus::Ready;
    t.store
        .set_task_status(&task.id, ready, None)
        .await
        .unwrap();
    assert_eq!(t.later().await, []);
}

#[tokio::test]
async fn what_was_there_before_the_first_start_is_old() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("test.db")).await.unwrap();
    let workspace = store.create_workspace("Acme", "").await.unwrap();
    let project = add(&store, &workspace.id, "billing-api").await;
    stuck(&store, &project).await;
    let desktop = Arc::new(StandIn::default());
    let mut notifier = Notifier::new(store, SharedDesktop(desktop.clone()));
    let now = Instant::now();
    for after in [0, 6, 12] {
        let at = now + Duration::from_secs(after);
        notifier.look(at, false).await.unwrap();
    }
    assert!(desktop.shown.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_desktop_that_shows_nothing_is_not_asked_again_and_again() {
    let broken = StandIn {
        is_broken: true,
        ..Default::default()
    };
    let mut t = Setup::with(broken).await;
    t.stuck().await;
    assert_eq!(t.later().await.len(), 1);
    assert_eq!(t.later().await, []);
}

/// Needs `dbus-run-session`: it runs itself again on a session bus of its own, with a desktop that this test plays.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs dbus-run-session"]
fn a_real_bus_carries_a_notification_and_its_click() {
    const INSIDE: &str = "LODESTONE_TEST_BUS";
    if std::env::var_os(INSIDE).is_some() {
        return on_a_bus_of_its_own();
    }
    let name = "notifications::tests::a_real_bus_carries_a_notification_and_its_click";
    // One that starts no programs: it would find the notifications of this computer.
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("bus.conf");
    let text = "<!DOCTYPE busconfig PUBLIC '-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN' \
        'http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd'>\
        <busconfig><type>session</type><listen>unix:tmpdir=/tmp</listen><policy context='default'>\
        <allow send_destination='*' eavesdrop='true'/><allow eavesdrop='true'/><allow own='*'/></policy></busconfig>";
    std::fs::write(&config, text).unwrap();
    let ended = std::process::Command::new("dbus-run-session")
        .arg("--config-file")
        .arg(&config)
        .arg("--")
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", name, "--ignored", "--nocapture"])
        .env(INSIDE, "1")
        .status();
    assert!(ended.unwrap().success());
}

#[cfg(target_os = "linux")]
fn on_a_bus_of_its_own() {
    use gio::glib::variant::ToVariant;
    use gio::glib::{MainContext, MainLoop, Variant};

    const NAME: &str = "org.freedesktop.Notifications";
    const PATH: &str = "/org/freedesktop/Notifications";
    let (clicked, clicks) = std::sync::mpsc::channel();
    let clicked = Mutex::new(clicked);
    let bus = session_bus::SessionBus::new(move |click| {
        clicked.lock().unwrap().send(click).unwrap();
    });
    assert!(!bus.is_there(), "nobody shows notifications yet");
    assert!(bus.show(&Note::trial()).is_err());

    let xml = "<node><interface name='org.freedesktop.Notifications'>\
        <method name='GetServerInformation'><arg type='s' direction='out'/><arg type='s' direction='out'/>\
        <arg type='s' direction='out'/><arg type='s' direction='out'/></method>\
        <method name='Notify'><arg type='s' direction='in'/><arg type='u' direction='in'/><arg type='s' direction='in'/>\
        <arg type='s' direction='in'/><arg type='s' direction='in'/><arg type='as' direction='in'/>\
        <arg type='a{sv}' direction='in'/><arg type='i' direction='in'/><arg type='u' direction='out'/></method>\
        </interface></node>";
    let (told, notes) = std::sync::mpsc::channel::<String>();
    let (is_ready, ready) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let context = MainContext::new();
        let listen = || {
            let nothing = None::<&gio::Cancellable>;
            let connection = gio::bus_get_sync(gio::BusType::Session, nothing).unwrap();
            let node = gio::DBusNodeInfo::for_xml(xml).unwrap();
            let interface = node.lookup_interface(NAME).unwrap();
            let answer = move |connection: gio::DBusConnection,
                               _: Option<&str>,
                               _: &str,
                               _: Option<&str>,
                               method: &str,
                               with: Variant,
                               call: gio::DBusMethodInvocation| {
                if method == "GetServerInformation" {
                    return call.return_value(Some(&("Test", "Acme", "1", "1.2").to_variant()));
                }
                told.send(with.print(false).to_string()).unwrap();
                call.return_value(Some(&(7_u32,).to_variant()));
                let say = |signal: &str, with: Variant| {
                    let sent = connection.emit_signal(None, PATH, NAME, signal, Some(&with));
                    sent.unwrap();
                };
                // Of another program, then another button, then the real one, twice.
                say("ActionInvoked", (8_u32, "default").to_variant());
                say("ActionInvoked", (7_u32, "other").to_variant());
                say("ActivationToken", (7_u32, "token-1").to_variant());
                say("ActionInvoked", (7_u32, "default").to_variant());
                say("ActionInvoked", (7_u32, "default").to_variant());
                say("NotificationClosed", (7_u32, 2_u32).to_variant());
            };
            let object = connection.register_object(PATH, &interface);
            object.method_call(answer).build().unwrap();
            let owned = connection.call_sync(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "RequestName",
                Some(&(NAME, 0_u32).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                2_000,
                nothing,
            );
            owned.unwrap();
            is_ready.send(()).unwrap();
            MainLoop::new(Some(&context), false).run();
        };
        context.with_thread_default(listen).unwrap();
    });
    let limit = Duration::from_secs(5);
    ready.recv_timeout(limit).unwrap();
    assert!(bus.is_there());
    let note = Note {
        title: "BIL-5 needs you".into(),
        body: "Work stopped.".into(),
        place: "/p/1/board?task=2".into(),
    };
    bus.show(&note).unwrap();
    let said = notes.recv_timeout(limit).unwrap();
    let expected =
        "('Lodestone', 0, '', 'BIL-5 needs you', 'Work stopped.', ['default', 'Open'], {}, -1)";
    assert_eq!(said, expected);
    let click = clicks.recv_timeout(limit).unwrap();
    assert_eq!(click.place, note.place);
    assert_eq!(click.token.as_deref(), Some("token-1"));
    let second = clicks.recv_timeout(Duration::from_millis(500));
    assert!(second.is_err(), "one click opens it once");
}
