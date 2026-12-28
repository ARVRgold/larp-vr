"""Build the controller-only LARP bridge from VIVR 0.9.196's pinned source."""
from pathlib import Path
import subprocess
import sys

revision = "f01bf7af590f97a54bd65872495d5c6afb0f9f2e"
root = Path(sys.argv[1]).resolve()
src = root / "larpvr" / "host-bridge"
host = root / "vivr_host" / "src"
if subprocess.check_output(["git", "-C", str(root), "rev-parse", "HEAD"], text=True).strip() != revision:
    sys.exit("Expected pinned VIVR revision " + revision)


def read(file):
    return file.read_text(encoding="utf-8")


def write(file, text):
    file.write_bytes(text.encode("utf-8"))


def cut(text, start, end, replacement=""):
    begin = text.index(start)
    return text[:begin] + replacement + text[text.index(end, begin):]


# Use the same input, pose and game state definitions as the shipped vivr.dll.
# Keep all D3D12 presenters and the standalone OpenXR session out of this DLL.
src = src / "src"
for name in ("fist", "holster", "padmap", "config", "wheel", "math", "shm"):
    write(src / (name+".rs"), read(host / (name+".rs")))

lib = read(src / "lib.rs")
lib = """//! Controller-only bridge for LARP VR + VIVR 0.9.196.
#![allow(dead_code)] // Only the motion subset of the upstream modules is used.
mod bridge;
mod config;
mod fist;
mod holster;
mod hooks;
mod loader;
mod logger;
mod math;
mod padmap;
mod shm;
mod wheel;

""" + lib[lib.index("use std::ffi::c_void;"):]
lib = cut(lib, "            logger::init", "        });", """            if !bridge::wanted() {
                return;
            }
            logger::init(HMODULE(module.0));
            log!("LARP VR motion-only bridge for VIVR 0.9.196");
            if bridge::install() {
                loader::install();
            }
""")
write(src / "lib.rs", lib)

# Keep only upstream's import helpers. No swapchain or presentation code.
hooks = read(src / "hooks.rs")
write(src / "hooks.rs", """use std::ffi::CStr;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{VirtualProtect, PAGE_PROTECTION_FLAGS, PAGE_READWRITE};
""" + hooks[hooks.index("pub(crate) unsafe fn write_ptr"):hooks.index("/// Puts ")]
       + hooks[hooks.index("unsafe fn rd<"):hooks.index("pub(crate) fn install()")])

logger = read(src / "logger.rs")
logger = cut(logger, "    let beside_game =", "    let beside_dll")
logger = logger.replace("let dir = beside_game\n        .or(beside_dll)", "let dir = beside_dll")
write(src / "logger.rs", logger)
shm = read(src / "shm.rs")
shm = cut(shm, "        // (0.5.42) The rings", "        // The hands' block")
write(src / "shm.rs", shm + read(Path(__file__).with_name("protocol_test.rs.in")))

loader = read(src / "loader.rs")
loader = cut(loader, "    if is_game {", "    if !looks_like_game")
loader = loader.replace('p.extension().is_some_and(|e| e.eq_ignore_ascii_case("dll"))',
                        'p.file_name().is_some_and(|e| e.eq_ignore_ascii_case("vivr.dll"))')
current = read(host / "loader.rs")
start = '        let mut config = std::fs::read(&toml)'
start_i = current.index(start)
end_i = current.index('        if config.len() > CONFIG_SIZE {', current.index('        if config.len() > CONFIG_SIZE {', start_i) + 1)
loader = cut(loader, "        let config = std::fs::read(&toml)", "        if config.len() > CONFIG_SIZE {",
             current[start_i:end_i])
loader += "\n" + current[current.index("fn without_comments"):current.index("\n}", current.index("fn without_comments"))+2] + "\n"
# Use VIper's public named-action queue, never OS keyboard events.
loader = loader.replace("struct Mod {", "struct Mod {\n    queue_dot: usize,")
loader = loader.replace("        mods.push(Mod {", """        let Some(queue_dot) = export("viper_queue_action") else {
            log!("VIVR: missing VIper action queue");
            continue;
        };
        mods.push(Mod {
            queue_dot,""")
loader = loader.replace("        linked += 1;", """        follow_dot(m.queue_dot, &m.config);
        linked += 1;""")
loader += read(Path(__file__).with_name("aim_dot.rs.in"))
write(src / "loader.rs", loader)

bridge = read(src / "bridge.rs")
bridge = cut(bridge, '    std::env::var("VIVR_PUENTE_LARPVR")', "\n}",
             '''    std::env::var("VIVR_PUENTE_LARPVR").as_deref() == Ok("1")
        && std::env::var("LARP_VR").as_deref() == Ok("1")''')
bridge = bridge.replace("pub(crate) fn install() {\n    shm::create();", """pub(crate) fn install() -> bool {
    if !shm::create() {
        log!("VIVR bridge: pose channels unavailable");
        return false;
    }""")
bridge = bridge.replace("        let n = patch_get_proc_address", """        if REAL_GPA.load(Ordering::SeqCst) == 0 {
            return false;
        }
        let n = patch_get_proc_address""")
bridge = bridge.replace("    }\n}\n\n// --- GetProcAddress", "        n != 0\n    }\n}\n\n// --- GetProcAddress")
bridge = bridge.replace("    pad: PadState,", """    pad: PadState,
    wheel: crate::wheel::Wheel,
    steer: Option<(crate::wheel::Steer, Instant)>,
    left_steers: bool,""")
bridge = bridge.replace("        focus: b(\"btn_b\"),", "        focus: b(\"btn_b\"),\n        chord: 0,")
bridge = bridge.replace("    shm::publish_hands(&hands, right_stick, left_stick, true, t, seq, frame);", """    publish_controls(&mut hands, flags, pos, orient, right_stick, left_stick, t, seq, frame);""")
bridge = bridge[:bridge.index("    let flags = if fresh", bridge.index("fn game_pad("))]
bridge += read(Path(__file__).with_name("controls.rs.in"))
write(src / "bridge.rs", bridge)
