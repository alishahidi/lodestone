//! Notifications of a Linux desktop: `org.freedesktop.Notifications` on the session bus.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use gio::glib::variant::ToVariant;
use gio::glib::{MainContext, MainLoop, Variant, VariantDict};
use gio::{
    BusType, Cancellable, DBusCallFlags, DBusConnection, DBusConnectionFlags, DBusSignalFlags,
    DBusSignalRef,
};

use super::{Click, Desktop, Note};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// The action of a click on the notification itself.
const CLICKED: &str = "default";
/// How long the desktop may take to answer, in milliseconds.
const ANSWER_MS: i32 = 2_000;

/// What each notification that is still there opens, and the token that came for it.
type Shown = Arc<Mutex<HashMap<u32, Click>>>;
type OnClick = Arc<dyn Fn(Click) + Send + Sync>;

/// The session bus. It is asked for only when there is something to show.
pub(super) struct SessionBus {
    on_click: OnClick,
    line: Mutex<Option<Line>>,
}

/// A connection, and the thread that hears what the desktop says on it.
struct Line {
    connection: DBusConnection,
    listening: MainLoop,
    shown: Shown,
}

impl Drop for Line {
    fn drop(&mut self) {
        self.listening.quit();
    }
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

impl SessionBus {
    /// `on_click` hears when the user clicks on a notification.
    pub(super) fn new(on_click: impl Fn(Click) + Send + Sync + 'static) -> Self {
        Self {
            on_click: Arc::new(on_click),
            line: Mutex::default(),
        }
    }

    /// Does something with the connection. It is made anew when there is none, or when it broke.
    fn with_line<T>(&self, ask: impl FnOnce(&Line) -> Result<T, String>) -> Result<T, String> {
        let mut line = lock(&self.line);
        if line.as_ref().is_some_and(|l| l.connection.is_closed()) {
            *line = None;
        }
        let line = match &mut *line {
            Some(line) => line,
            none => none.insert(Line::open(Arc::clone(&self.on_click))?),
        };
        ask(line)
    }
}

impl Desktop for SessionBus {
    fn is_there(&self) -> bool {
        self.with_line(|line| line.call("GetServerInformation", None))
            .is_ok()
    }

    fn show(&self, note: &Note) -> Result<(), String> {
        self.with_line(|line| line.show(note))
    }
}

impl Line {
    /// A connection of its own. The one that programs share ends the process when the bus goes away.
    fn open(on_click: OnClick) -> Result<Self, String> {
        let nothing = None::<&Cancellable>;
        let address = gio::dbus_address_get_for_bus_sync(BusType::Session, nothing);
        let flags = DBusConnectionFlags::AUTHENTICATION_CLIENT
            | DBusConnectionFlags::MESSAGE_BUS_CONNECTION;
        let connection = address
            .and_then(|a| DBusConnection::for_address_sync(&a, flags, None, nothing))
            .map_err(|e| e.message().to_owned())?;
        let shown = Shown::default();
        let context = MainContext::new();
        let line = Self {
            connection: connection.clone(),
            listening: MainLoop::new(Some(&context), false),
            shown: Arc::clone(&shown),
        };
        let listening = line.listening.clone();
        let thread = std::thread::Builder::new().name("notifications".into());
        thread
            .spawn(move || {
                let listen = || {
                    let hear = move |signal: DBusSignalRef<'_>| hear(&signal, &shown, &on_click);
                    let _heard = connection.subscribe_to_signal(
                        Some(NAME),
                        Some(NAME),
                        None,
                        Some(PATH),
                        None,
                        DBusSignalFlags::NONE,
                        hear,
                    );
                    listening.run();
                };
                if let Err(e) = context.with_thread_default(listen) {
                    tracing::warn!(error = %e, "clicks on notifications are not heard");
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(line)
    }

    fn call(&self, method: &str, with: Option<&Variant>) -> Result<Variant, String> {
        self.connection
            .call_sync(
                Some(NAME),
                PATH,
                NAME,
                method,
                with,
                None,
                DBusCallFlags::NONE,
                ANSWER_MS,
                None::<&Cancellable>,
            )
            .map_err(|e| e.message().to_owned())
    }

    fn show(&self, note: &Note) -> Result<(), String> {
        let (replaces, icon, stays_as_usual) = (0_u32, "", -1_i32);
        let actions = vec![CLICKED, "Open"];
        let hints = VariantDict::new(None).end();
        let with = Variant::tuple_from_iter([
            "Lodestone".to_variant(),
            replaces.to_variant(),
            icon.to_variant(),
            note.title.to_variant(),
            note.body.to_variant(),
            actions.to_variant(),
            hints,
            stays_as_usual.to_variant(),
        ]);
        // Held until its number is known: a click could come before.
        let mut shown = lock(&self.shown);
        let answer = self.call("Notify", Some(&with))?;
        let (id,) = answer
            .get::<(u32,)>()
            .ok_or("The desktop gave an answer that nobody understands.")?;
        let click = Click {
            place: note.place.clone(),
            token: None,
        };
        shown.insert(id, click);
        Ok(())
    }
}

/// What the desktop says about a notification. It also says it about those of other programs.
fn hear(signal: &DBusSignalRef<'_>, shown: &Shown, on_click: &OnClick) {
    match signal.signal_name {
        "ActivationToken" => {
            if let Some((id, token)) = signal.parameters.get::<(u32, String)>() {
                if let Some(click) = lock(shown).get_mut(&id) {
                    click.token = Some(token);
                }
            }
        }
        "ActionInvoked" => {
            let said = signal.parameters.get::<(u32, String)>();
            let ours = said.filter(|(_, action)| action == CLICKED);
            let click = ours.and_then(|(id, _)| lock(shown).remove(&id));
            if let Some(click) = click {
                on_click(click);
            }
        }
        "NotificationClosed" => {
            if let Some((id, _)) = signal.parameters.get::<(u32, u32)>() {
                lock(shown).remove(&id);
            }
        }
        _ => {}
    }
}
