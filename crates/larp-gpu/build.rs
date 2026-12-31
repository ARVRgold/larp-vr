//! Builds the D3D12 helpers and the optional VR history pipelines for Windows.

#[path = "../../shaders/dxc.rs"]
mod compiler;

fn vr_history_shaders() {
    let compiler = compiler::dxc();
    let output = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"));
    let reflection = "src/xr/reflections/snapshot.hlsl";
    let gi = "src/xr/gi/stereo_gi.hlsl";
    println!("cargo:rerun-if-env-changed=DXC");
    println!("cargo:rerun-if-changed=../../shaders/dxc.rs");
    println!("cargo:rerun-if-changed={reflection}");
    println!("cargo:rerun-if-changed={gi}");
    let fringes = "src/vr/no_fringes.hlsl";
    println!("cargo:rerun-if-changed={fringes}");
    let mask="src/vr/dual/decal/mask.hlsl";
    println!("cargo:rerun-if-changed={mask}");
    for (source, name, define) in [
        (gi, "stereo_gi.dxil", None),
        (mask, "native-mask.dxil", None),
        (fringes, "no-fringes.dxil", None),
        (reflection, "reflection-p35-opaque.dxil", Some("REFLECTION_ALPHA=0")),
        (reflection, "reflection-p35-alpha.dxil", Some("REFLECTION_ALPHA=1")),
    ] {
        let mut command = std::process::Command::new(&compiler);
        let profile = if source == fringes { "ps_6_6" } else { "cs_6_6" };
        command.args(["-nologo", "-T", profile, "-E", "main", "-HV", "2021", "-O3", "-Qstrip_reflect"]);
        if let Some(value) = define {
            command.args(["-D", value]);
        }
        let result = command.arg(source).arg("-Fo").arg(output.join(name))
            .output().unwrap_or_else(|e| panic!("cannot start {} for {source}: {e}", compiler.display()));
        assert!(result.status.success(), "{name}: {}", String::from_utf8_lossy(&result.stderr));
    }
}

fn main() {
    println!("cargo:rerun-if-changed=d3d12ma");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    vr_history_shaders();
    native_probe_shaders();
    println!("cargo:rerun-if-changed=src/vr/pd.cpp");
    println!("cargo:rerun-if-changed=src/vr/pd_list.inl");
    println!("cargo:rerun-if-changed=src/vr/pd_prepare.inl");
    println!("cargo:rustc-link-lib=d3dcompiler");
    println!("cargo:rustc-link-lib=bcrypt");
    let mut build = cc::Build::new();
    build
        .cpp(true)
        .std("c++17")
        // Avoid MSVC 17.10+ constexpr std::mutex ABI break (0xc0000005 in MSVCP140.dll!_Mtx_lock
        // on machines with Visual C++ Redistributable < 14.40).
        .define("_DISABLE_CONSTEXPR_MUTEX_CONSTRUCTOR", None)
        .include("d3d12ma")
        .file("d3d12ma/D3D12MemAlloc.cpp")
        .file("d3d12ma/shim.cpp")
        .file("src/vr/pd.cpp")
        .warnings(false);
    // The shim catches what its counts throw (`d3d12ma/shim.cpp`); without
    // `/EHsc` MSVC catches it but runs no destructor on the way, so a lock
    // taken by a guard stays taken. GCC and Clang unwind by default.
    // (LarpCity PR #5691.)
    if build.get_compiler().is_like_msvc() {
        build.flag("/EHsc");
    }
    build.compile("larp_d3d12ma");
    // Keep MSVC's SEH in plain C, separate from the C++ shim's /EHsc.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
        && std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64")
    {
        cc::Build::new().file("d3d12ma/seh_guard.c").compile("larp_seh_guard");
    }
    // MinGW needs libuuid.a for D3D12MA's IID_IUnknown (PR #356).
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        println!("cargo:rustc-link-lib=uuid");
    }
}

include!("native_probes.rs");

// Keep stock shaders and the non-VR package intact. Compile an embedded version
// of each screen-space GI shader with one extra float3 in the host root data.
// Transform the ray once, just before traversal, including near/far retries.
fn native_probe_shaders() {
    use std::{fs, path::PathBuf, process::Command};
    println!("cargo:rerun-if-changed=native_probes.rs");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let compiler = compiler::dxc();
    let mut variants = String::from("&[\n");
    let common_path = "../../shaders/replace/trace_shadow_rays.hlsli";
    println!("cargo:rerun-if-changed={common_path}");
    let common = fs::read_to_string(common_path).unwrap();
    let gi = PROBES.iter().map(|&(id, count, _, _)| (id, count, false));
    let mirrors = |id: &str| PROBES[REFLECTIONS..].iter().any(|p| p.0 == id);
    let local = LOCAL_SHADOWS.iter().map(|&(id, _)| (id, 1, true));
    let sun = SUN_SHADOWS.iter().map(|&(id, _, count)| (id, count, false));
    for (id, count, shadow) in gi.chain(local).chain(sun) {
        let directional = SUN_SHADOWS.iter().any(|&(key,_,_)| id == key);
        let path = format!("../../shaders/replace/{id}.compute.hlsl");
        println!("cargo:rerun-if-changed={path}");
        let source = fs::read_to_string(path).unwrap();
        // Five tracers share a ray query helper, two have an inline query.
        // Expand only this private copy so the shipped shaders stay unchanged.
        let source = if shadow {
            source.replace("#include \"trace_shadow_rays.hlsli\"", &common)
        } else { source };
        let source = if directional { native_sun_source(&source, count) } else { source };
        let mut hlsl = String::new();
        let mut sites = 0;
        let (mut cb, mut declared) = (false, false);
        for line in source.lines() {
            if line.trim_start().starts_with("cbuffer ") && line.contains("register(b0, space0)") {
                cb = true;
            }
            if let Some((_, args)) = line.trim().split_once(".TraceRayInline(")
                && !line.trim_start().starts_with("//")
            {
                let ray = args.rsplit_once(',').unwrap().1.trim().strip_suffix(");").unwrap();
                assert!(ray.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
                if directional {
                    // The query and its alpha-test candidates already use the shifted origin.
                } else if shadow {
                    hlsl.push_str(&format!("if (any(nativeProbeOffset != 0.0f)) {{ {ray}.Origin += nativeProbeOffset; }}\n"));
                } else {
                    if mirrors(id) {
                        hlsl.push_str(&format!("nativeMirror({ray});\n"));
                    }
                    hlsl.push_str(&format!("{ray}.Origin += nativeProbeOffset;\n"));
                }
                sites += 1;
            }
            hlsl.push_str(line);
            hlsl.push('\n');
            if cb && line.trim() == "{" {
                // The views' heap places take c5 in the tracers of reflections.
                if mirrors(id) {
                    hlsl.push_str("    float3 nativeProbeOffset : packoffset(c6);\n");
                    hlsl.push_str("    uint nativeMirrors : packoffset(c6.w);\n");
                    for (i, name) in ["Middle", "Left", "Right"].iter().enumerate() {
                        hlsl.push_str(&format!("    float3 nativeMirror{name} : packoffset(c{});\n", 7 + i));
                    }
                } else {
                    hlsl.push_str("    float3 nativeProbeOffset : packoffset(c5);\n");
                }
                cb = false;
                declared = true;
            }
            if declared && line.trim() == "};" {
                declared = false;
                if mirrors(id) {
                    hlsl.push_str(NATIVE_MIRROR);
                }
            }
        }
        assert_eq!(sites, count, "{id}");
        assert_eq!(hlsl.matches("float3 nativeProbeOffset").count(), 1);
        let src = out.join(format!("{id}.hlsl"));
        fs::write(&src, hlsl).unwrap();
        let result = Command::new(&compiler)
            .args(["-nologo", "-T", "cs_6_6", "-E", "main", "-HV", "2021", "-O3", "-Qstrip_reflect"])
            .arg(src).arg("-Fo").arg(out.join(format!("{id}.dxil"))).output().unwrap();
        assert!(result.status.success(), "{id}: {}", String::from_utf8_lossy(&result.stderr));
        variants.push_str(&format!("include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{id}.dxil\")) as &[u8],\n"));
    }
    fs::write(out.join("probe_variants.rs"), variants + "]").unwrap();
}

// What a mirror near the eyes shows. The mirrors of a vehicle are hardly wider than the two eyes
// are apart: each eye sees another part of the road, or the inside of the vehicle. So the ray's
// direction, the view's turned back at the surface, is taken from nearer the middle of the eyes.
// The place on the mirror stays. A second trace of the same ray, from where the first gave up,
// goes on in the same direction.
// A curved mirror shows more around what its middle does. The switches and places are
// `vr::comfort::Mirrors`. How a glass at the side really stands is in the ray, and is noted for
// `rt::mirror_normals`: larp-hle turns it by that. The ray itself must not turn by much: what it
// hits is lit by a later program, which takes the direction from the glass again.
const NATIVE_MIRROR: &str = "
static float3 nativeMirrorAt;
static float3 nativeMirrorWas;
static float3 nativeMirrorNow;
static bool nativeMirrorSet = false;
bool nativeMirrorCurve(float3 centre, float outwards, uint note, float3 at, float3 normal)
{
    float away = dot(centre - at, centre - at);
    if (away > 0.09f) { return false; }
    if (note != 0u && away < 0.0036f) { rt_counts.Store4(note, uint4(asuint(normal), nativeMirrors)); }
    if ((nativeMirrors & 0x40000000u) == 0u) { return true; }
    float round = (float((nativeMirrors >> 15) & 0x7fffu) / 32767.0f - 0.5f) * 6.2831853f;
    float up = float(nativeMirrors & 0x7fffu) / 16383.5f - 1.0f;
    float3 back = float3(float2(cos(round), sin(round)) * sqrt(saturate(1.0f - up * up)), up);
    float3 aim = normalize(back + float3(-back.y, back.x, 0.0f) * (outwards * 0.09f));
    float along = dot(nativeMirrorNow, aim);
    float curve = lerp(1.0f, 1.8f, smoothstep(0.80f, 0.95f, along));
    nativeMirrorNow = normalize(aim * along + (nativeMirrorNow - aim * along) * curve);
    return true;
}
void nativeMirror(inout RayDesc ray)
{
    if (nativeMirrors == 0u) { return; }
    if (!nativeMirrorSet || any(abs(ray.Direction - nativeMirrorWas) > 1e-6f))
    {
        nativeMirrorSet = true;
        nativeMirrorAt = ray.Origin;
        nativeMirrorWas = ray.Direction;
        nativeMirrorNow = ray.Direction;
        float away = length(ray.Origin);
        float3 seen = ray.Origin / max(away, 1e-4f);
        float3 normal = ray.Direction - seen;
        float bent = dot(normal, normal);
        float together = 0.75f * saturate((2.6f - away) / 0.8f);
        float3 other = ray.Origin + nativeProbeOffset * together;
        if (bent > 1e-6f && dot(other, other) > 1e-4f)
        {
            normal *= rsqrt(bent);
            float3 to = normalize(other);
            float into = dot(to, normal);
            if (into < 0.0f)
            {
                nativeMirrorNow = to - 2.0f * into * normal;
                // From the middle of the eyes, as the places are.
                float3 at = ray.Origin + nativeProbeOffset;
                if (!nativeMirrorCurve(nativeMirrorMiddle, 0.0f, 0u, at, normal)
                    && !nativeMirrorCurve(nativeMirrorLeft, -1.0f, 34064u, at, normal))
                {
                    nativeMirrorCurve(nativeMirrorRight, 1.0f, 34080u, at, normal);
                }
            }
        }
    }
    ray.Origin += (nativeMirrorNow - nativeMirrorWas) * dot(ray.Origin - nativeMirrorAt, nativeMirrorWas);
    ray.Direction = nativeMirrorNow;
}
";

// Rebase only the ray query, including the alpha test's world-space hit.
// Keep the original camera-relative scalars for reprojection after the query.
fn native_sun_source(source: &str, expected: usize) -> String {
    let mut result = String::new();
    let mut origin = String::new();
    let mut xyz = Vec::new();
    let mut count = 0;
    let mut candidates = false;
    for line in source.lines() {
        let trimmed=line.trim();
        let mut patched=line.to_owned();
        if let Some((var, args)) = trimmed.strip_prefix("float3 ").and_then(|s|s.split_once(" = float3("))
            && var.ends_with("_origin")
        {
            assert!(!candidates);
            origin=var.to_owned();
            xyz=args.strip_suffix(");").unwrap().split(", ").collect();
            assert_eq!(xyz.len(),3);
            count+=1;
            patched.push_str(&format!("\nif (any(nativeProbeOffset != 0.0f)) {{ {origin} += nativeProbeOffset; }}"));
        }
        if trimmed.contains(".TraceRayInline(") && !trimmed.starts_with("//") {
            assert!(!origin.is_empty() && !candidates);
            candidates=true;
        }
        if candidates && trimmed.contains(".CommittedStatus()") {
            candidates=false;
            origin.clear();
        }
        if candidates && !trimmed.starts_with("//") {
            for (&component, axis) in xyz.iter().zip(["x","y","z"]) {
                for delim in [",",")"] {
                    patched=patched.replace(&format!(" {component}{delim}"),&format!(" {origin}.{axis}{delim}"));
                }
            }
        }
        result.push_str(&patched);
        result.push('\n');
    }
    assert_eq!(count,expected);
    assert!(!candidates);
    result
}
