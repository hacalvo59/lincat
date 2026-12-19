//! display: pantalla propia vía DRM/KMS, sin libc, sin Wayland, sin compositor.
//!
//! Toma el control de la tarjeta (DRM master), elige el primer conector conectado,
//! crea dos dumb buffers (doble buffer) y presenta con page-flip esperando al vblank.
//! Al soltarse (`Drop`) restaura el modo anterior y devuelve el master.
#![no_std]

use core::fmt;
use kernel as k;

/// Los planos superpuestos de la placa (lo que más se mueve, sin copiar píxeles).
pub mod planos;
pub use planos::{planos, InfoPlano, MAX_TOMADOS};
use rustgraph_render::Surface;

// ── Estructuras del kernel (include/uapi/drm/drm_mode.h) ────────────────

#[repr(C)]
#[derive(Copy, Clone)]
struct ModeInfo {
    clock: u32,
    hdisplay: u16,
    hsync_start: u16,
    hsync_end: u16,
    htotal: u16,
    hskew: u16,
    vdisplay: u16,
    vsync_start: u16,
    vsync_end: u16,
    vtotal: u16,
    vscan: u16,
    vrefresh: u32,
    flags: u32,
    typ: u32,
    name: [u8; 32],
}
impl ModeInfo {
    const ZERO: Self = Self {
        clock: 0, hdisplay: 0, hsync_start: 0, hsync_end: 0, htotal: 0, hskew: 0,
        vdisplay: 0, vsync_start: 0, vsync_end: 0, vtotal: 0, vscan: 0,
        vrefresh: 0, flags: 0, typ: 0, name: [0; 32],
    };
}

#[repr(C)]
#[derive(Copy, Clone)]
struct CardRes {
    fb_id_ptr: u64,
    crtc_id_ptr: u64,
    connector_id_ptr: u64,
    encoder_id_ptr: u64,
    count_fbs: u32,
    count_crtcs: u32,
    count_connectors: u32,
    count_encoders: u32,
    min_width: u32,
    max_width: u32,
    min_height: u32,
    max_height: u32,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct GetConnector {
    encoders_ptr: u64,
    modes_ptr: u64,
    props_ptr: u64,
    prop_values_ptr: u64,
    count_modes: u32,
    count_props: u32,
    count_encoders: u32,
    encoder_id: u32,
    connector_id: u32,
    connector_type: u32,
    connector_type_id: u32,
    connection: u32,
    mm_width: u32,
    mm_height: u32,
    subpixel: u32,
    pad: u32,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct GetEncoder {
    encoder_id: u32,
    encoder_type: u32,
    crtc_id: u32,
    possible_crtcs: u32,
    possible_clones: u32,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Crtc {
    set_connectors_ptr: u64,
    count_connectors: u32,
    crtc_id: u32,
    fb_id: u32,
    x: u32,
    y: u32,
    gamma_size: u32,
    mode_valid: u32,
    mode: ModeInfo,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct CreateDumb {
    height: u32,
    width: u32,
    bpp: u32,
    flags: u32,
    handle: u32,
    pitch: u32,
    size: u64,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct MapDumb {
    handle: u32,
    pad: u32,
    offset: u64,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct FbCmd {
    fb_id: u32,
    width: u32,
    height: u32,
    pitch: u32,
    bpp: u32,
    depth: u32,
    handle: u32,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct PageFlip {
    crtc_id: u32,
    fb_id: u32,
    flags: u32,
    reserved: u32,
    user_data: u64,
}

// ── Números de ioctl (codificación genérica, igual en x86_64 y aarch64) ─

const fn iowr(nr: usize, size: usize) -> usize {
    (3 << 30) | (size << 16) | ((b'd' as usize) << 8) | nr
}
const fn io(nr: usize) -> usize {
    ((b'd' as usize) << 8) | nr
}

const SET_MASTER: usize = io(0x1e);
const DROP_MASTER: usize = io(0x1f);
const GETRESOURCES: usize = iowr(0xA0, core::mem::size_of::<CardRes>());
const GETCRTC: usize = iowr(0xA1, core::mem::size_of::<Crtc>());
const SETCRTC: usize = iowr(0xA2, core::mem::size_of::<Crtc>());
const GETENCODER: usize = iowr(0xA6, core::mem::size_of::<GetEncoder>());
const GETCONNECTOR: usize = iowr(0xA7, core::mem::size_of::<GetConnector>());
const ADDFB: usize = iowr(0xAE, core::mem::size_of::<FbCmd>());
const RMFB: usize = iowr(0xAF, 4);
const PAGE_FLIP: usize = iowr(0xB0, core::mem::size_of::<PageFlip>());
const CREATE_DUMB: usize = iowr(0xB2, core::mem::size_of::<CreateDumb>());
const MAP_DUMB: usize = iowr(0xB3, core::mem::size_of::<MapDumb>());
const DESTROY_DUMB: usize = iowr(0xB4, 4);

const CONNECTED: u32 = 1;
const MODE_TYPE_PREFERRED: u32 = 1 << 3;
const PAGE_FLIP_EVENT: u32 = 1;
const EVENT_FLIP_COMPLETE: u32 = 2;

const MAX_IDS: usize = 32;
const MAX_MODES: usize = 64;
const MAX_ENCODERS: usize = 16;

// ── Errores ─────────────────────────────────────────────────────────────

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum DisplayError {
    Sys(k::Errno, &'static str),
    SinConectorActivo,
    SinCrtc,
    DemasiadosRecursos,
    /// No queda un plano superpuesto libre para esta salida (o ya hay `MAX_TOMADOS`).
    SinPlano,
}

impl fmt::Display for DisplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DisplayError::Sys(e, op) => write!(f, "{} falló (errno {})", op, e.0),
            DisplayError::SinConectorActivo => f.write_str("no hay ningún monitor conectado"),
            DisplayError::SinCrtc => f.write_str("no hay CRTC disponible para el conector"),
            DisplayError::DemasiadosRecursos => f.write_str("la tarjeta expone más recursos de los soportados"),
            DisplayError::SinPlano => f.write_str("no queda un plano superpuesto libre para esta salida"),
        }
    }
}

type R<T> = Result<T, DisplayError>;

fn sys<T>(r: k::Res<T>, op: &'static str) -> R<T> {
    r.map_err(|e| DisplayError::Sys(e, op))
}

/// ioctl DRM con reintento en EINTR/EAGAIN (como `drmIoctl`).
fn drm<T>(fd: i32, req: usize, arg: &mut T, op: &'static str) -> R<()> {
    loop {
        match k::ioctl(fd, req, arg as *mut T as usize) {
            Ok(_) => return Ok(()),
            Err(e) if e.0 == k::EINTR || e.0 == k::EAGAIN => continue,
            Err(e) => return Err(DisplayError::Sys(e, op)),
        }
    }
}

// ── Pantalla ────────────────────────────────────────────────────────────

#[derive(Copy, Clone)]
struct Dumb {
    handle: u32,
    fb_id: u32,
    size: usize,
    pitch: u32,
    map: *mut u8,
}

pub struct Display {
    fd: i32,
    crtc_id: u32,
    connector_id: u32,
    /// El tipo de la salida elegida (los tipos de DRM: 11 HDMI-A, 10 DisplayPort, 14 eDP…).
    tipo_salida: u32,
    mode: ModeInfo,
    saved: Crtc,
    saved_valid: bool,
    master: bool,
    bufs: [Dumb; 2],
    nbufs: usize, // buffers ya creados (para limpiar bien si falla a medias)
    front: usize,
    /// Planos superpuestos tomados (por número).
    planos: [Option<planos::Tomado>; MAX_TOMADOS],
}

/// La salida de video que se prefiere (una tarjeta puede tener varias: la pantalla de la notebook y
/// un HDMI, por ejemplo). Si la preferida no está conectada, se usa la primera conectada.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Salida {
    /// La primera conectada (como siempre).
    Cualquiera,
    /// La pantalla interna (eDP, LVDS o DSI).
    Interna,
    Hdmi,
    DisplayPort,
}

impl Salida {
    /// De un texto de configuración: "hdmi", "dp" o "displayport", "interna"; otro, `Cualquiera`.
    pub fn de_texto(t: &[u8]) -> Salida {
        let mut b = [0u8; 16];
        let n = t.len().min(16);
        for i in 0..n {
            b[i] = t[i].to_ascii_lowercase();
        }
        match &b[..n] {
            b"hdmi" => Salida::Hdmi,
            b"dp" | b"displayport" => Salida::DisplayPort,
            b"interna" | b"edp" | b"lvds" => Salida::Interna,
            _ => Salida::Cualquiera,
        }
    }

    /// ¿Es de esta clase el conector de tipo `t` (los tipos de DRM)?
    fn acepta(self, t: u32) -> bool {
        match self {
            Salida::Cualquiera => true,
            Salida::Hdmi => t == 11 || t == 12,
            Salida::DisplayPort => t == 10,
            Salida::Interna => t == 14 || t == 7 || t == 16,
        }
    }
}

/// El nombre de un tipo de conector de DRM.
pub fn nombre_tipo(t: u32) -> &'static str {
    match t {
        11 | 12 => "HDMI",
        10 => "DisplayPort",
        14 | 7 | 16 => "interna",
        1 => "VGA",
        2 | 3 | 4 => "DVI",
        _ => "otra",
    }
}

/// **Las salidas de la tarjeta**, sin tomarla (solo consulta; no hace falta ser el dueño de la
/// pantalla): por cada conector, `f(tipo, número, conectada, modos, ancho y alto del preferido)`.
pub fn salidas(path: &[u8], mut f: impl FnMut(&'static str, u32, bool, usize, u32, u32)) -> R<()> {
    let fd = sys(k::open(path, k::O_RDWR | k::O_CLOEXEC), "open")?;
    let r = (|| {
        let mut res: CardRes = unsafe { core::mem::zeroed() };
        drm(fd, GETRESOURCES, &mut res, "GETRESOURCES")?;
        let nconn = res.count_connectors as usize;
        if nconn > MAX_IDS || res.count_crtcs as usize > MAX_IDS {
            return Err(DisplayError::DemasiadosRecursos);
        }
        let mut crtc_ids = [0u32; MAX_IDS];
        let mut conn_ids = [0u32; MAX_IDS];
        res.crtc_id_ptr = crtc_ids.as_mut_ptr() as u64;
        res.connector_id_ptr = conn_ids.as_mut_ptr() as u64;
        res.count_fbs = 0;
        res.count_encoders = 0;
        res.fb_id_ptr = 0;
        res.encoder_id_ptr = 0;
        drm(fd, GETRESOURCES, &mut res, "GETRESOURCES")?;
        for &cid in &conn_ids[..nconn] {
            let mut c: GetConnector = unsafe { core::mem::zeroed() };
            c.connector_id = cid;
            drm(fd, GETCONNECTOR, &mut c, "GETCONNECTOR")?;
            let nm = (c.count_modes as usize).min(MAX_MODES);
            let (mut w, mut h) = (0, 0);
            if nm > 0 {
                let mut modes = [ModeInfo::ZERO; MAX_MODES];
                let mut c2: GetConnector = unsafe { core::mem::zeroed() };
                c2.connector_id = cid;
                c2.count_modes = nm as u32;
                c2.modes_ptr = modes.as_mut_ptr() as u64;
                drm(fd, GETCONNECTOR, &mut c2, "GETCONNECTOR")?;
                let m = modes[..nm].iter().find(|m| m.typ & MODE_TYPE_PREFERRED != 0).copied().unwrap_or(modes[0]);
                (w, h) = (m.hdisplay as u32, m.vdisplay as u32);
            }
            f(nombre_tipo(c.connector_type), c.connector_type_id, c.connection == CONNECTED, c.count_modes as usize, w, h);
        }
        Ok(())
    })();
    let _ = k::close(fd);
    r
}

impl Display {
    /// El nombre de la salida elegida ("HDMI", "DisplayPort", "interna"…), para mostrarlo.
    pub fn nombre_salida(&self) -> &'static str {
        nombre_tipo(self.tipo_salida)
    }

    /// `path` terminado en 0, p. ej. `b"/dev/dri/card0\0"`. La primera salida conectada.
    pub fn open(path: &[u8]) -> R<Display> {
        Display::open_salida(path, Salida::Cualquiera)
    }

    /// Placas que prueba [`Display::abrir_primera`]: `/dev/dri/card0` a `card3`.
    pub const PLACAS: u8 = 4;

    /// La primera placa de `/dev/dri/card0` a `card3` que abre una pantalla (según la máquina,
    /// la de la salida de video no siempre es la 0), prefiriendo la salida `salida`. Si ninguna
    /// abre, el error de la última.
    pub fn abrir_primera(salida: Salida) -> R<Display> {
        let mut ruta = *b"/dev/dri/card0\0";
        let mut ultimo = None;
        for i in 0..Self::PLACAS {
            ruta[13] = b'0' + i;
            match Display::open_salida(&ruta, salida) {
                Ok(d) => return Ok(d),
                Err(e) => ultimo = Some(e),
            }
        }
        Err(ultimo.expect("PLACAS es más de cero"))
    }

    /// Como [`Display::open`], prefiriendo la salida `salida` si está conectada.
    pub fn open_salida(path: &[u8], salida: Salida) -> R<Display> {
        let fd = sys(k::open(path, k::O_RDWR | k::O_CLOEXEC), "open")?;
        // Desde aquí, `Drop` es el único dueño de la limpieza (también ante errores a medias).
        let mut d = Display {
            fd,
            crtc_id: 0,
            connector_id: 0,
            tipo_salida: 0,
            mode: ModeInfo::ZERO,
            saved: unsafe { core::mem::zeroed() },
            saved_valid: false,
            master: false,
            bufs: [Dumb { handle: 0, fb_id: 0, size: 0, pitch: 0, map: core::ptr::null_mut() }; 2],
            nbufs: 0,
            front: 0,
            planos: [None; MAX_TOMADOS],
        };
        d.configurar(salida)?;
        Ok(d)
    }

    fn configurar(&mut self, salida: Salida) -> R<()> {
        let fd = self.fd;
        sys(k::ioctl(fd, SET_MASTER, 0), "DRM_IOCTL_SET_MASTER (¿hay otro compositor activo?)")?;
        self.master = true;

        // Recursos (dos pasadas: primero cuentas, luego datos).
        let mut res: CardRes = unsafe { core::mem::zeroed() };
        drm(fd, GETRESOURCES, &mut res, "GETRESOURCES")?;
        let (ncrtc, nconn) = (res.count_crtcs as usize, res.count_connectors as usize);
        if ncrtc > MAX_IDS || nconn > MAX_IDS {
            return Err(DisplayError::DemasiadosRecursos);
        }
        let mut crtc_ids = [0u32; MAX_IDS];
        let mut conn_ids = [0u32; MAX_IDS];
        res.crtc_id_ptr = crtc_ids.as_mut_ptr() as u64;
        res.connector_id_ptr = conn_ids.as_mut_ptr() as u64;
        res.count_fbs = 0;
        res.count_encoders = 0;
        res.fb_id_ptr = 0;
        res.encoder_id_ptr = 0;
        drm(fd, GETRESOURCES, &mut res, "GETRESOURCES")?;

        // El primer conector conectado con modos de la salida preferida; si no hay, el primero
        // conectado.
        let mut elegido: Option<(u32, ModeInfo, u32, u32)> = None; // (conector, modo, crtc, tipo)
        let mut primero: Option<(u32, ModeInfo, u32, u32)> = None;
        let mut sin_crtc = false;
        for &cid in &conn_ids[..nconn] {
            let mut c: GetConnector = unsafe { core::mem::zeroed() };
            c.connector_id = cid;
            drm(fd, GETCONNECTOR, &mut c, "GETCONNECTOR")?;
            let (nm, ne) = (c.count_modes as usize, c.count_encoders as usize);
            if c.connection != CONNECTED || nm == 0 || nm > MAX_MODES || ne > MAX_ENCODERS {
                continue;
            }
            let mut modes = [ModeInfo::ZERO; MAX_MODES];
            let mut encs = [0u32; MAX_ENCODERS];
            let mut c2: GetConnector = unsafe { core::mem::zeroed() };
            c2.connector_id = cid;
            c2.count_modes = nm as u32;
            c2.modes_ptr = modes.as_mut_ptr() as u64;
            c2.count_encoders = ne as u32;
            c2.encoders_ptr = encs.as_mut_ptr() as u64;
            drm(fd, GETCONNECTOR, &mut c2, "GETCONNECTOR")?;

            let modo = modes[..nm]
                .iter()
                .find(|m| m.typ & MODE_TYPE_PREFERRED != 0)
                .copied()
                .unwrap_or(modes[0]);

            // CRTC: el del encoder actual, o el primero compatible.
            let mut crtc = 0u32;
            if c2.encoder_id != 0 {
                let mut e = GetEncoder { encoder_id: c2.encoder_id, encoder_type: 0, crtc_id: 0, possible_crtcs: 0, possible_clones: 0 };
                drm(fd, GETENCODER, &mut e, "GETENCODER")?;
                crtc = e.crtc_id;
            }
            if crtc == 0 {
                'busca: for &eid in &encs[..ne] {
                    let mut e = GetEncoder { encoder_id: eid, encoder_type: 0, crtc_id: 0, possible_crtcs: 0, possible_clones: 0 };
                    drm(fd, GETENCODER, &mut e, "GETENCODER")?;
                    for (i, &id) in crtc_ids[..ncrtc].iter().enumerate() {
                        if e.possible_crtcs & (1 << i) != 0 {
                            crtc = id;
                            break 'busca;
                        }
                    }
                }
            }
            if crtc == 0 {
                sin_crtc = true;
                continue;
            }
            primero.get_or_insert((cid, modo, crtc, c.connector_type));
            if salida.acepta(c.connector_type) {
                elegido = Some((cid, modo, crtc, c.connector_type));
                break;
            }
        }
        let (connector_id, mode, crtc_id, tipo) = elegido.or(primero).ok_or(if sin_crtc { DisplayError::SinCrtc } else { DisplayError::SinConectorActivo })?;
        self.connector_id = connector_id;
        self.tipo_salida = tipo;
        self.mode = mode;
        self.crtc_id = crtc_id;

        self.saved.crtc_id = crtc_id;
        drm(fd, GETCRTC, &mut self.saved, "GETCRTC")?;
        self.saved_valid = true;

        let (w, h) = (mode.hdisplay as u32, mode.vdisplay as u32);
        for i in 0..2 {
            self.bufs[i] = Self::crear_buffer(fd, w, h)?;
            self.nbufs = i + 1;
        }
        let mut sc = Crtc {
            set_connectors_ptr: &self.connector_id as *const u32 as u64,
            count_connectors: 1,
            crtc_id,
            fb_id: self.bufs[0].fb_id,
            x: 0,
            y: 0,
            gamma_size: 0,
            mode_valid: 1,
            mode,
        };
        drm(fd, SETCRTC, &mut sc, "SETCRTC")?;
        Ok(())
    }

    fn crear_buffer(fd: i32, w: u32, h: u32) -> R<Dumb> {
        Self::crear_buffer_con(fd, w, h, 24)
    }

    /// Un buffer de 32 bits por píxel; `profundidad` 24 = XRGB (la pantalla), 32 = ARGB (con
    /// opacidad, para los planos).
    fn crear_buffer_con(fd: i32, w: u32, h: u32, profundidad: u32) -> R<Dumb> {
        let mut c = CreateDumb { height: h, width: w, bpp: 32, flags: 0, handle: 0, pitch: 0, size: 0 };
        drm(fd, CREATE_DUMB, &mut c, "CREATE_DUMB")?;
        let mut b = Dumb { handle: c.handle, fb_id: 0, size: c.size as usize, pitch: c.pitch, map: core::ptr::null_mut() };

        let mut fb = FbCmd { fb_id: 0, width: w, height: h, pitch: c.pitch, bpp: 32, depth: profundidad, handle: c.handle };
        if let Err(e) = drm(fd, ADDFB, &mut fb, "ADDFB") {
            let mut dd = c.handle;
            let _ = k::ioctl(fd, DESTROY_DUMB, &mut dd as *mut u32 as usize);
            return Err(e);
        }
        b.fb_id = fb.fb_id;

        let mut m = MapDumb { handle: c.handle, pad: 0, offset: 0 };
        let r = drm(fd, MAP_DUMB, &mut m, "MAP_DUMB")
            .and_then(|_| sys(k::mmap_fd(fd, b.size, m.offset as usize), "mmap"));
        match r {
            Ok(p) => {
                b.map = p;
                unsafe { core::ptr::write_bytes(p, 0, b.size) };
                Ok(b)
            }
            Err(e) => {
                Self::liberar(fd, &b);
                Err(e)
            }
        }
    }

    fn liberar(fd: i32, b: &Dumb) {
        unsafe {
            if !b.map.is_null() {
                let _ = k::munmap(b.map, b.size);
            }
        }
        if b.fb_id != 0 {
            let mut id = b.fb_id;
            let _ = k::ioctl(fd, RMFB, &mut id as *mut u32 as usize);
        }
        let mut h = b.handle;
        let _ = k::ioctl(fd, DESTROY_DUMB, &mut h as *mut u32 as usize);
    }

    pub fn width(&self) -> u32 {
        self.mode.hdisplay as u32
    }
    pub fn height(&self) -> u32 {
        self.mode.vdisplay as u32
    }
    pub fn refresh_hz(&self) -> u32 {
        self.mode.vrefresh
    }

    /// Superficie del buffer *trasero* (el que no se ve). XRGB8888: R=16, G=8, B=0.
    pub fn back(&self) -> Surface {
        let b = &self.bufs[1 - self.front];
        // SAFETY: el mmap cubre `size >= pitch * height` bytes y vive mientras viva `self`.
        unsafe {
            Surface::new(b.map as *mut u32, self.width(), self.height(), b.pitch / 4, 16, 8, 0)
        }
    }

    /// Muestra el buffer trasero y bloquea hasta que el flip se completa (vblank).
    pub fn present(&mut self) -> R<()> {
        let back = 1 - self.front;
        let mut pf = PageFlip {
            crtc_id: self.crtc_id,
            fb_id: self.bufs[back].fb_id,
            flags: PAGE_FLIP_EVENT,
            reserved: 0,
            user_data: 0,
        };
        drm(self.fd, PAGE_FLIP, &mut pf, "PAGE_FLIP")?;

        // Espera el evento de fin de flip (struct drm_event_vblank = 32 bytes).
        let mut ev = [0u8; 32];
        loop {
            match k::read(self.fd, &mut ev) {
                Ok(n) if n >= 8 => {
                    let tipo = u32::from_ne_bytes([ev[0], ev[1], ev[2], ev[3]]);
                    if tipo == EVENT_FLIP_COMPLETE {
                        break;
                    }
                }
                Ok(_) => {}
                Err(e) if e.0 == k::EINTR || e.0 == k::EAGAIN => {}
                Err(e) => return Err(DisplayError::Sys(e, "read(evento DRM)")),
            }
        }
        self.front = back;
        Ok(())
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        self.soltar_planos();
        if self.saved_valid {
            // Restaura el modo previo (o apaga el CRTC si no tenía ninguno).
            let mut conn = self.connector_id;
            let mut rc = self.saved;
            if rc.mode_valid != 0 && rc.fb_id != 0 {
                rc.set_connectors_ptr = &mut conn as *mut u32 as u64;
                rc.count_connectors = 1;
            } else {
                rc.set_connectors_ptr = 0;
                rc.count_connectors = 0;
                rc.fb_id = 0;
                rc.mode_valid = 0;
            }
            let _ = k::ioctl(self.fd, SETCRTC, &mut rc as *mut Crtc as usize);
        }
        for i in 0..self.nbufs {
            Self::liberar(self.fd, &self.bufs[i]);
        }
        if self.master {
            let _ = k::ioctl(self.fd, DROP_MASTER, 0);
        }
        let _ = k::close(self.fd);
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn la_salida_preferida() {
        assert_eq!(Salida::de_texto(b"HDMI"), Salida::Hdmi);
        assert_eq!(Salida::de_texto(b"dp"), Salida::DisplayPort);
        assert_eq!(Salida::de_texto(b"interna"), Salida::Interna);
        assert_eq!(Salida::de_texto(b""), Salida::Cualquiera);
        // Los tipos de conector de DRM: HDMI-A 11, DisplayPort 10, eDP 14.
        assert!(Salida::Hdmi.acepta(11) && !Salida::Hdmi.acepta(14));
        assert!(Salida::Interna.acepta(14) && Salida::Cualquiera.acepta(10));
    }

    use super::*;
    use core::mem::size_of;

    /// Tamaños de uapi/drm/drm_mode.h y números de ioctl conocidos de libdrm.
    #[test]
    fn abi_drm() {
        assert_eq!(size_of::<ModeInfo>(), 68);
        assert_eq!(size_of::<CardRes>(), 64);
        assert_eq!(size_of::<GetConnector>(), 80);
        assert_eq!(size_of::<GetEncoder>(), 20);
        assert_eq!(size_of::<Crtc>(), 104);
        assert_eq!(size_of::<CreateDumb>(), 32);
        assert_eq!(size_of::<MapDumb>(), 16);
        assert_eq!(size_of::<FbCmd>(), 28);
        assert_eq!(size_of::<PageFlip>(), 24);
        assert_eq!(SET_MASTER, 0x641e);
        assert_eq!(DROP_MASTER, 0x641f);
        assert_eq!(GETRESOURCES, 0xC04064A0);
        assert_eq!(GETCRTC, 0xC06864A1);
        assert_eq!(SETCRTC, 0xC06864A2);
        assert_eq!(GETENCODER, 0xC01464A6);
        assert_eq!(GETCONNECTOR, 0xC05064A7);
        assert_eq!(ADDFB, 0xC01C64AE);
        assert_eq!(RMFB, 0xC00464AF);
        assert_eq!(PAGE_FLIP, 0xC01864B0);
        assert_eq!(CREATE_DUMB, 0xC02064B2);
        assert_eq!(MAP_DUMB, 0xC01064B3);
        assert_eq!(DESTROY_DUMB, 0xC00464B4);
    }

    #[test]
    fn sin_tarjeta_da_error_limpio() {
        assert!(matches!(
            Display::open(b"/no/existe/card0\0"),
            Err(DisplayError::Sys(k::Errno(2), "open"))
        ));
    }
}
