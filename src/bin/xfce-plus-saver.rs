//! Plays the screen savers of the Plus! themes, for XScreenSaver and
//! xfce4-screensaver. Nothing of the original programs is run.

use std::error::Error;
use std::fs::File;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use rustix::fs::{FlockOperation, flock};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    ConnectionExt, CreateGCAux, CreateWindowAux, EventMask, Gcontext, ImageFormat, ImageOrder,
    Rectangle, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use xfce_plus::saver::{Kind, Player, Program, Rect};
use xfce_plus::sound::{Playing, runtime_directory, to_pcm};

const USAGE: &str = "usage: xfce-plus-saver [-root | -window-id ID] [--scale N] [--sound] \
                     (FILE.dll | --blocks PICTURE | --lens PICTURE | --tiles PICTURE | \
                     --slides FOLDER | --shapes FOLDER | \
                     --original FILE.scr)";

struct Options {
    window: Option<Window>,
    root: bool,
    scale: Option<u32>,
    sound: bool,
    kind: Kind,
    file: PathBuf,
}

fn window_id(text: &str) -> Option<Window> {
    match text.strip_prefix("0x") {
        Some(digits) => Window::from_str_radix(digits, 16).ok(),
        None => text.parse().ok(),
    }
}

fn options() -> Option<Options> {
    let mut arguments = std::env::args_os().skip(1);
    let mut window = std::env::var("XSCREENSAVER_WINDOW")
        .ok()
        .and_then(|id| window_id(&id));
    let (mut root, mut scale, mut file) = (false, None, None);
    let mut sound = false;
    let mut kind = Kind::Scene;
    while let Some(argument) = arguments.next() {
        match argument.to_str() {
            Some("-root" | "--root") => root = true,
            Some("--sound") => sound = true,
            Some("--blocks") => kind = Kind::Blocks,
            Some("--lens") => kind = Kind::Lens,
            Some("--tiles") => kind = Kind::Tiles,
            Some("--slides") => kind = Kind::Slides,
            Some("--shapes") => kind = Kind::Shapes,
            Some("--original") => kind = Kind::Original,
            Some("-window-id" | "--window-id") => {
                window = Some(window_id(arguments.next()?.to_str()?)?);
            }
            Some("--scale") => {
                let value = arguments.next()?.to_str()?.parse().ok()?;
                scale = Some(value).filter(|value| (1..=16).contains(value));
                scale?;
            }
            Some(option) if option.starts_with('-') => return None,
            _ if file.is_none() => file = Some(PathBuf::from(argument)),
            _ => return None,
        }
    }
    Some(Options {
        window,
        root,
        scale,
        sound,
        kind,
        file: file?,
    })
}

/// Plays one sound at a time.
struct Speaker {
    /// Shared with the screen savers of the other monitors: only one is heard.
    lock: File,
    playing: Option<Playing>,
}

impl Speaker {
    fn new() -> std::io::Result<Self> {
        let path = runtime_directory().join("xfce-plus-saver.lock");
        Ok(Self {
            lock: File::create(path)?,
            playing: None,
        })
    }

    fn play(&mut self, sound: &[u8]) -> Result<(), String> {
        // It is free again when the program that holds it ends.
        if flock(&self.lock, FlockOperation::NonBlockingLockExclusive).is_err() {
            return Ok(());
        }
        self.playing = None;
        self.playing = Some(Playing::start(to_pcm(sound.to_vec())?)?);
        Ok(())
    }
}

struct Screen {
    connection: RustConnection,
    window: Window,
    context: Gcontext,
    depth: u8,
    size: [u32; 2],
    scale: u32,
}

impl Screen {
    /// Draws a part of the scene, enlarged.
    fn draw(&self, player: &Player, area: Rect) -> Result<(), Box<dyn Error>> {
        const HEADER: usize = 32;
        let scale = self.scale as usize;
        let width = (area.right - area.left) as usize;
        let pixels = player.draw(area);
        let big_endian = self.connection.setup().image_byte_order == ImageOrder::MSB_FIRST;
        let mut rows = Vec::with_capacity(pixels.len() * scale * scale * 4);
        for row in pixels.chunks_exact(width) {
            let start = rows.len();
            for &pixel in row {
                let bytes = if big_endian {
                    pixel.to_be_bytes()
                } else {
                    pixel.to_le_bytes()
                };
                for _ in 0..scale {
                    rows.extend_from_slice(&bytes);
                }
            }
            let end = rows.len();
            for _ in 1..scale {
                rows.extend_from_within(start..end);
            }
        }
        // Requests have a maximum size.
        let row_size = width * scale * 4;
        let limit = (self.connection.maximum_request_bytes() - HEADER) / row_size;
        let mut y = area.top * self.scale as i32;
        for part in rows.chunks(limit.max(1) * row_size) {
            let height = part.len() / row_size;
            self.connection.put_image(
                ImageFormat::Z_PIXMAP,
                self.window,
                self.context,
                (width * scale) as u16,
                height as u16,
                (area.left * self.scale as i32) as i16,
                y as i16,
                0,
                self.depth,
                part,
            )?;
            y += height as i32;
        }
        Ok(())
    }

    /// Whether this is the small picture of a settings window, which is silent.
    fn is_preview(&self) -> bool {
        self.size[0] < 640 || self.size[1] < 480
    }

    /// The size of the scene: borders thinner than a pixel of it are covered.
    fn scene_size(&self) -> [i32; 2] {
        self.size.map(|size| size.div_ceil(self.scale) as i32)
    }
}

/// The file, or those of the folder in the order of their names.
fn read(options: &Options) -> std::io::Result<Vec<Vec<u8>>> {
    if !matches!(options.kind, Kind::Slides | Kind::Shapes) {
        return Ok(vec![std::fs::read(&options.file)?]);
    }
    let mut files = std::fs::read_dir(&options.file)?
        .map(|file| Ok(file?.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    files.sort();
    files.iter().map(std::fs::read).collect()
}

fn run(options: &Options) -> Result<(), Box<dyn Error>> {
    let files = read(options).map_err(|error| format!("{}: {error}", options.file.display()))?;
    // Fails before anything is shown.
    let program = Program {
        kind: options.kind,
        files,
    };
    program
        .check()
        .map_err(|error| format!("{}: {error}", options.file.display()))?;

    let (connection, number) = x11rb::connect(None)?;
    let screen = connection.setup().roots[number].clone();
    let window = match options.window {
        Some(window) => window,
        None if options.root => screen.root,
        None => {
            let window = connection.generate_id()?;
            connection.create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                window,
                screen.root,
                0,
                0,
                800,
                600,
                0,
                WindowClass::INPUT_OUTPUT,
                x11rb::COPY_FROM_PARENT,
                &CreateWindowAux::new()
                    .background_pixel(screen.black_pixel)
                    .event_mask(EventMask::EXPOSURE),
            )?;
            connection.map_window(window)?;
            window
        }
    };
    let context = connection.generate_id()?;
    connection.create_gc(
        context,
        window,
        &CreateGCAux::new().foreground(screen.black_pixel),
    )?;

    let mut speaker = None;
    if options.sound {
        match Speaker::new() {
            Ok(new) => speaker = Some(new),
            Err(error) => eprintln!("xfce-plus-saver: no sound: {error}"),
        }
    }
    let mut current: Option<(Screen, Player)> = None;
    let mut connection = Some(connection);
    let start = Instant::now();
    let mut started = 0;
    let mut next_check = Duration::ZERO;
    loop {
        // The window may be resized. Asking also tells when it is gone.
        const CHECK_PERIOD: Duration = Duration::from_millis(500);
        let mut is_new = false;
        if start.elapsed() >= next_check {
            next_check = start.elapsed() + CHECK_PERIOD;
            let known = current.as_ref().map(|(screen, _)| &screen.connection);
            let geometry = known
                .or(connection.as_ref())
                .ok_or("no connection")?
                .get_geometry(window)?
                .reply()?;
            let size = [u32::from(geometry.width), u32::from(geometry.height)];
            if current
                .as_ref()
                .is_none_or(|(screen, _)| screen.size != size)
            {
                let connection = match current.take() {
                    Some((screen, _)) => screen.connection,
                    None => connection.take().ok_or("no connection")?,
                };
                if !matches!(geometry.depth, 24 | 32) {
                    return Err("only true color screens are supported".into());
                }
                let screen = Screen {
                    connection,
                    window,
                    context,
                    depth: geometry.depth,
                    size,
                    scale: options.scale.unwrap_or_else(|| program.scale(size[1])),
                };
                let seed = SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .map_or(1, |time| time.as_millis() as u32);
                let player = program.start(screen.scene_size(), seed)?;
                started = start.elapsed().as_millis() as u32;
                screen.connection.poly_fill_rectangle(
                    window,
                    context,
                    &[Rectangle {
                        x: 0,
                        y: 0,
                        width: geometry.width,
                        height: geometry.height,
                    }],
                )?;
                current = Some((screen, player));
                is_new = true;
            }
        }
        let (screen, player) = current.as_mut().ok_or("no screen")?;
        let whole = Rect::of_size(screen.scene_size());
        let mut changes = player.update(start.elapsed().as_millis() as u32 - started);
        if let (Some(sound), Some(output)) = (player.take_sound(), &mut speaker)
            && !screen.is_preview()
            && let Err(error) = output.play(sound)
        {
            eprintln!("xfce-plus-saver: no sound: {error}");
            speaker = None;
        }
        while let Some(event) = screen.connection.poll_for_event()? {
            if matches!(event, Event::Expose(_)) {
                changes = vec![whole];
            }
        }
        if is_new {
            changes = vec![whole];
        }
        for change in changes {
            if let Some(change) = change.intersect(whole) {
                screen.draw(player, change)?;
            }
        }
        screen.connection.sync()?;
        std::thread::sleep(Duration::from_millis(u64::from(player.idle_time())));
    }
}

fn main() {
    let Some(options) = options() else {
        eprintln!("{USAGE}");
        std::process::exit(2);
    };
    if let Err(error) = run(&options) {
        eprintln!("xfce-plus-saver: {error}");
        std::process::exit(1);
    }
}
