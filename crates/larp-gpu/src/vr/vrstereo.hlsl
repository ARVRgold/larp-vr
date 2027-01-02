// vrstereo.hlsl - D3D12 HLSL port of VIVR's depth-based stereo warp (vrstereo.comp).
//
// Builds left and right OpenXR eye images from a single rendered game frame + its
// reversed-Z depth buffer:
//   Phase 0 (CS_Splat): computes per-depth-texel disparity into `dmap` and splats
//                       foreground occlusion marks (`InterlockedMax`) into `land`.
//   Phase 1 (CS_Warp) : per eye pixel, traces the OpenXR head-frame ray through
//                       head-to-window rotation `rot` onto the game's true-size
//                       window, runs VIVR's 4-step fixed-point backward disparity
//                       warp + 6-step bisection edge finder + `land` occlusion
//                       check, fills disocclusion holes (mirror or 4x4 blur),
//                       samples via Catmull-Rom + FidelityFX CAS sharpening,
//                       applies HDR PQ->SDR / gamma / edge fade / UI composite,
//                       and writes directly to `eye_l` / `eye_r`.
//   Phase 2 (CS_Clear): clears `land` on 16-bit tag wrap or initialization.

cbuffer PC : register(b0)
{
    uint src_w;        // 0: source color width
    uint src_h;        // 1: source color height
    uint rw;           // 2: active depth render width
    uint rh;           // 3: active depth render height
    uint eye_w;        // 4: per-eye output width
    uint eye_h;        // 5: per-eye output height
    float sx;          // 6: src_w / rw
    float sy;          // 7: src_h / rh
    float near_z;      // 8: near plane in metres
    float k;           // 9: eye_px * metres (disparity = k / z)
    float cap;         // 10: max disparity in eye_px
    float tw;          // 11: window half-width tangent
    float th;          // 12: window half-height tangent
    float out_l;       // 13: left eye temple tangent (positive)
    float in_l;        // 14: left eye nose tangent (positive)
    float top_l;       // 15: left eye up tangent (positive)
    float bot_l;       // 16: left eye down tangent (positive)
    float in_r;        // 17: right eye nose tangent (positive)
    float out_r;       // 18: right eye temple tangent (positive)
    float top_r;       // 19: right eye up tangent (positive)
    float bot_r;       // 20: right eye down tangent (positive)
    float rot0, rot1, rot2; // 21..23: head-to-window 3x3 row 0
    float rot3, rot4, rot5; // 24..26: head-to-window 3x3 row 1
    float rot6, rot7, rot8; // 27..29: head-to-window 3x3 row 2
    float sharp;       // 30: CAS sharpening 0..1
    float white_nits;  // 31: HDR white point in nits
    float gamma_lift;  // 32: dark-scene gamma lift (1.0 = off)
    float edge_fade;   // 33: window edge fade in radians. -1 and less: as wide as the view, and the rest is how far it is narrowed (ease.rs)
    float roll_rad;    // 34: head roll for baseline tilt (radians)
    float reticle_tx;  // 35: VR motion-aim reticle horizontal tangent (+right)
    uint flags;        // 36: bit 0 HDR PQ, bit 1 hole mirror, bit 2 Catmull-Rom,
                       //     bit 3 depth_inverted (reversed-Z), bit 4 has_ui_plane,
                       //     bit 5 edge-guided depth, bit 6 flat (no depth), bit 9 reticle
    uint tag_hi;       // 37: (pair_tag << 16) for `land` marks
    float far_z;       // 38: far plane in metres (for non-inverted depth)
    float conv_px;     // 39: convergence offset in eye_px (0 = parallel VIVR, >0 = converged dual-eye)
    float asw_lx;      // 40: ASW left-eye camera move right (metres)
    float asw_ly;      // 41: ASW left-eye camera move up (metres)
    float asw_lz;      // 42: ASW left-eye camera move forward (metres)
    uint  asw_stale;   // 43: older AER eye index (0 = left, 1 = right, 2 = none)
    float asw_rx;      // 44: ASW right-eye camera move right (metres)
    float asw_ry;      // 45: ASW right-eye camera move up (metres)
    float asw_rz;      // 46: ASW right-eye camera move forward (metres)
    float asw_qr_x;    // 47: AER right-eye relative TimeWarp quaternion x
    float asw_qr_y;    // 48: AER right-eye relative TimeWarp quaternion y
    float asw_qr_z;    // 49: AER right-eye relative TimeWarp quaternion z
    float asw_qr_w;    // 50: AER right-eye relative TimeWarp quaternion w
    float reticle_ty;  // 51: VR motion-aim reticle vertical tangent (+up)
    float clamp_tw;    // 52: horizontal half-FOV clamp tangent (<= tw)
    float clamp_th;    // 53: vertical half-FOV clamp tangent (<= th)
    float ui_scale;    // 54: HUD/UI scale toward FOV center (0.30..1.0; <1 pulls HUD into VR sweet spot)
    float aim_shift;   // 55: aiming eye split (+0.5 right eye on the game camera, -0.5 left, 0 symmetric)
    uint hand_r0;      // 56: right hand centre x | y (packed halves, head frame metres)
    uint hand_r1;      // 57: right hand centre z | pointer tip x
    uint hand_r2;      // 58: pointer tip y | tip z
    uint hand_l0;      // 59: left hand centre x | y
    uint hand_l1;      // 60: left hand centre z | 0
    float eye_half;    // 61: half the eye separation (metres)
    float afw_baseline; // 62: signed eye separation in game units
};

static const uint F_HDR            = 1u << 0;
static const uint F_HOLE_MIRROR    = 1u << 1;
static const uint F_CATMULL_ROM    = 1u << 2;
static const uint F_DEPTH_INVERTED = 1u << 3;
static const uint F_HAS_UI         = 1u << 4;
static const uint F_EDGE_GUIDE     = 1u << 5;
// AER-only (`F_AER` set; `CS_Splat` / `F_EDGE_GUIDE` unused): per-eye off-axis Asymmetric AER.
static const uint F_ASYM_CANT      = 1u << 5;
static const uint F_FLAT           = 1u << 6;
static const uint F_OUT_LINEAR     = 1u << 7;
static const uint F_AER            = 1u << 8;
static const uint F_RETICLE        = 1u << 9;
static const uint F_HIDE_UI_CENTER = 1u << 10;
static const uint F_HANDS          = 1u << 11;
static const uint F_AFW            = 1u << 12;
static const uint F_HYBRID         = 1u << 13;
static const uint F_FOLLOW         = 1u << 14;
static const uint F_PREDICT        = 1u << 15;
static const uint F_AMBIENT_FILL   = 1u << 16;
// Depth 3D only (never overlaps `near_mm = flags >> 17`, which is AER/AFW only).
static const uint F_D3D_PRIOR      = 1u << 17;
// Late Head Warp (`late_warp.rs`): Native Stereo only, never together with F_AFW.
static const uint F_LATE           = 1u << 19;
// With F_LATE: a generated in-between picture. Its near surfaces trail a soft smear.
static const uint F_LATE_BETWEEN   = 1u << 20;
// With F_LATE: the picture is as wide as the view, so only a turn uncovers something beside it.
static const uint F_LATE_FILL      = 1u << 21;
// View Tilt (`view_tilt.rs`): `aim_shift` holds how far down the picture's camera was pitched
// (radians). Only with F_AER or F_FLAT, never together with F_AFW.
static const uint F_VIEW_TILT      = 1u << 22;
// The interface plane is a fade to or from black (`cover.rs`): over the whole view, not on the
// HUD's panel. Never together with F_AFW.
static const uint F_VEIL           = 1u << 23;
// The picture is a rifle scope's (`scope.rs`): `reticle_tx` and `reticle_ty` hold how far the eye is
// beside its middle. Only with F_AER, never together with F_AFW.
static const uint F_SCOPE          = 1u << 24;
// With F_LATE: `land` holds how the hands moved since the picture was drawn (`late_hands.rs`).
static const uint F_LATE_HANDS     = 1u << 25;
// With F_LATE: `dep` and `old_dep` are of the picture on show, one between two, and not of the pair
// it was made from, which are in `pair_l` and `pair_r`.
static const uint F_LATE_OWN       = 1u << 26;

// CS_WarpLate and CS_WarpHands are CS_Warp for Late Head Warp alone, where some of the switches are
// known (`LATE_ONLY` in `stereo.rs`): with everything else in it the shader is a third slower. The
// first leaves out where a hand can be, the second does that and nothing else.
#ifdef FOR_CS_WarpLate
#define CS_Warp CS_WarpLate
#define LATE_ONLY
#endif
#ifdef FOR_CS_WarpHands
#define CS_Warp CS_WarpHands
#define LATE_ONLY
#endif
#ifdef LATE_ONLY
uint late_flags() { return (flags & ~(F_FLAT | F_AFW | F_PREDICT | F_HYBRID | F_D3D_PRIOR)) | F_AER | F_LATE | F_DEPTH_INVERTED; }
#define flags late_flags()
#endif

float scope_stroke(float2 p, float2 a, float2 b)
{
    float2 d = b - a;
    return length(p - a - d * saturate(dot(p - a, d) / dot(d, d)));
}

// How far `p` is from a sign of up to seven strokes, 0.57 wide and 1 high.
float scope_sign(float2 p, uint strokes)
{
    static const float4 ENDS[7] = {
        float4(0.0, 1.0, 0.57, 1.0), float4(0.57, 0.5, 0.57, 1.0), float4(0.57, 0.0, 0.57, 0.5), float4(0.0, 0.0, 0.57, 0.0),
        float4(0.0, 0.0, 0.0, 0.5), float4(0.0, 0.5, 0.0, 1.0), float4(0.0, 0.5, 0.57, 0.5)
    };
    float off = 9.0;
    for (uint i = 0u; i < 7u; i++)
        if ((strokes & (1u << i)) != 0u)
            off = min(off, scope_stroke(p, ENDS[i].xy, ENDS[i].zw));
    return off;
}

float scope_digit(float2 p, uint n)
{
    static const uint STROKES[10] = { 0x3F, 0x06, 0x5B, 0x4F, 0x66, 0x6D, 0x7D, 0x07, 0x7F, 0x6F };
    return scope_sign(p, STROKES[n % 10u]);
}

// How far `p` is from the picture of what changes the zoom: the left grip, LG in the title's own
// hints, and a stick that goes up and down. 2.6 wide, 1 high.
float scope_keys(float2 p)
{
    float d = min(scope_sign(p, 0x38), scope_sign(p - float2(0.82, 0.0), 0x3D));
    p -= float2(2.12, 0.5);
    d = min(d, abs(length(p) - 0.30));
    p.y = abs(p.y);
    // A little triangle above it and one below.
    return min(d, max(p.y - 0.80, abs(p.x) * 0.87 + (p.y - 0.80) * 0.5) + (p.y < 0.52 ? 1.0 : 0.0));
}

// A rifle's scope over the picture. `at`: from the middle of its window to the rim at 1, right and
// down. `px`: a pixel of the eye in that. `zoom`: how much it enlarges, 0 for binoculars, which have
// marks of their own.
float3 through_scope(float3 c, float2 at, float px, uint zoom)
{
    float from = length(at);
    if (zoom == 0u)
        return c * (1.0 - smoothstep(0.57, 0.60, from));
    // The cross as in the title's own scope: hairlines, posts farther out, and below the middle rows
    // of dots that grow wider. With a light edge, for dark ground.
    float2 a = abs(at);
    float2 m = a.x > a.y ? a : a.yx; // along the line, across it
    float off = m.y - (m.x > 0.72 ? 0.0105 : 0.0030);
    float row = round(at.y / 0.11);
    if (row >= 1.0 && row <= 5.0)
    {
        float dot_at = min(round(a.x / 0.05), row + 1.0);
        off = min(off, length(float2(a.x - dot_at * 0.05, at.y - row * 0.11)) - 0.0055);
    }
    c = lerp(c, float3(0.72, 0.72, 0.72), 0.45 * saturate(0.5 - (off - 0.003) / px));
    c *= 1.0 - 0.96 * saturate(0.5 - off / px);
    // Its middle is red and found at once: a dot with four strokes round it.
    float red = min(max(m.y - max(0.0045, 0.8 * px), max(0.022 - m.x, m.x - 0.085)), from - max(0.008, 1.5 * px));
    c *= 1.0 - 0.85 * saturate(0.5 - (red - 0.004) / px);
    c = lerp(c, float3(1.0, 0.08, 0.04), saturate(0.5 - red / px));
    // The light that comes through is a disc a little wider than the window. It moves away from the
    // side the eye went to.
    float light = 1.0 - smoothstep(-0.20, 0.0, length(at + 1.5 * float2(reticle_tx, -reticle_ty)) - 1.14);
    c *= light * saturate(0.5 - (from - 0.985) / px);
    // The zoom beside it, low on the left.
    if (from > 1.0 && at.x > -1.15 && at.x < -0.70 && at.y > 0.50 && at.y < 0.80)
    {
        float2 p = (float2(at.x, -at.y) - float2(zoom > 9u ? -1.066 : -1.023, -0.705)) / 0.119;
        float d = 9.0;
        if (zoom > 9u)
        {
            d = scope_digit(p, zoom / 10u);
            p.x -= 0.82;
        }
        d = min(d, scope_digit(p, zoom));
        p.x -= 0.82;
        d = min(d, min(scope_stroke(p, float2(0.0, 0.21), float2(0.46, 0.67)), scope_stroke(p, float2(0.0, 0.67), float2(0.46, 0.21))));
        c += 0.8 * saturate(0.5 - (d - 0.055) * 0.119 / px);
    }
    // What changes it, as low on the right.
    if (from > 1.0 && at.x > 0.70 && at.x < 1.15 && at.y > 0.50 && at.y < 0.80)
        c += 0.55 * saturate(0.5 - (scope_keys((float2(at.x, -at.y) - float2(0.830, -0.690)) / 0.100) - 0.055) * 0.100 / px);
    return c;
}

// Each eye's share of the disparity: +-0.5 normally; the aiming eye (VIVR) moves the split so one
// eye gets 0 (the game's own camera, sights aligned) and the other the whole parallax.
float eye_fac(int e)
{
    return (e == 0 ? 0.5 : -0.5) + aim_shift;
}

float2 unpack_h2(uint v)
{
    return float2(f16tof32(v & 0xffffu), f16tof32(v >> 16));
}

Texture2D<float4> motion_tex : register(t5);
Texture2D<float> old_dep : register(t6);
Texture2D<float4> real_l : register(t7);
Texture2D<float4> real_r : register(t8);
// The title's material class of each texel of the two depths, in green (Late Hands).
Texture2D<uint2> class_l : register(t9);
Texture2D<uint2> class_r : register(t10);
// `CS_People` makes it of them: both eyes side by side.
Texture2D<float2> person_tex : register(t11);
// The depth of the pair, that of both eyes. The same as `dep` and `old_dep` without F_LATE_OWN.
Texture2D<float>  pair_l   : register(t12);
Texture2D<float>  pair_r   : register(t13);
// The pair without its hands (`CS_Backdrop`), both eyes side by side: colors, and inverse distances
// (0: nothing known). Then the one remembered before it.
Texture2D<float4> back_tex : register(t14);
Texture2D<float>  back_inv : register(t15);
Texture2D<float4> past_tex : register(t16);
Texture2D<float>  past_inv : register(t17);

Texture2D<float4> src      : register(t0);
Texture2D<float>  dep      : register(t1);
Texture2D<float4> ui_tex   : register(t2);
Texture2D<float>  dmap_srv : register(t3);
Texture2D<float4> src_r    : register(t4);

RWTexture2D<float>      dmap_uav : register(u0);
RWStructuredBuffer<uint> land    : register(u1);
// `land`: the aim's depth and time, the scope's focus and a spare word, the marks on what the hands
// can take (two words each), then the splatted depth. The same numbers as in `stereo.rs`.
static const uint LAND_MARKS = 4u;
static const uint LAND_HEAD  = LAND_MARKS + 2u * 32u;
RWTexture2D<float4>     eye_l    : register(u2);
RWTexture2D<float4>     eye_r    : register(u3);
RWTexture2D<float2>     person_uav : register(u4);
RWTexture2D<float4>     back_uav : register(u5);
RWTexture2D<float>      back_inv_uav : register(u6);

SamplerState lin_clamp : register(s0);

static const float2 RETICLE_HALF = float2(0.045, 0.08);
static const float2 SPLIT_RETICLE_HALF = float2(0.018, 0.032);

// VIVR draws a red disc into the HUD. Preserve its red core even when
// pointing straight ahead, masking only a small area around the game sight.
bool hide_game_marker(float2 uv, float4 pixel)
{
    if ((flags & F_HIDE_UI_CENTER) == 0u) return false;
    if (reticle_tx != -4096.0) return all(abs(uv - 0.5) < RETICLE_HALF);
    bool red = pixel.r > 2.0 * max(pixel.g, pixel.b);
    return !red && all(abs(uv - 0.5) < SPLIT_RETICLE_HALF);
}

// How much of the view the title's fade hides: what all corners of its plane have.
float title_fade()
{
    if ((flags & (F_VEIL | F_AFW)) != F_VEIL)
        return 0.0;
    float2 a = float2(ui_tex.SampleLevel(lin_clamp, float2(0.04, 0.05), 0.0).a, ui_tex.SampleLevel(lin_clamp, float2(0.96, 0.95), 0.0).a);
    return min(a.x, a.y);
}

// Probes 24 dense points (~24 px spacing at 4K) just outside the tight 138x138 px
// `SPLIT_RETICLE_HALF` box. Returns true when the perimeter has low, uniform alpha
// (`a_max < 0.50` and `a_max - a_min < 0.08`), meaning any visible pixels inside are
// an isolated center aiming dot/crosshair/hit-marker (even over a faint ADS vignette)
// rather than a nearby interaction prompt (`[Δ] PICK UP`), wide banner, or sniper scope.
bool is_isolated_center_reticle(out float4 bg_sample)
{
    static const float2 P = float2(0.019, 0.034);
    float a_max = 0.0;
    float a_min = 1.0;
    bg_sample = float4(0.0, 0.0, 0.0, 0.0);
    [unroll] for (int ix = -3; ix <= 3; ++ix)
    {
        float dx = (float)ix * (P.x / 3.0);
        float4 st = ui_tex.SampleLevel(lin_clamp, float2(0.5 + dx, 0.5 - P.y), 0.0);
        float4 sb = ui_tex.SampleLevel(lin_clamp, float2(0.5 + dx, 0.5 + P.y), 0.0);
        a_max = max(a_max, max(st.a, sb.a));
        if (st.a < a_min) { a_min = st.a; bg_sample = st; }
        if (sb.a < a_min) { a_min = sb.a; bg_sample = sb; }
    }
    [unroll] for (int iy = -2; iy <= 2; ++iy)
    {
        float dy = (float)iy * (P.y / 3.0);
        float4 sl = ui_tex.SampleLevel(lin_clamp, float2(0.5 - P.x, 0.5 + dy), 0.0);
        float4 sr = ui_tex.SampleLevel(lin_clamp, float2(0.5 + P.x, 0.5 + dy), 0.0);
        a_max = max(a_max, max(sl.a, sr.a));
        if (sl.a < a_min) { a_min = sl.a; bg_sample = sl; }
        if (sr.a < a_min) { a_min = sr.a; bg_sample = sr; }
    }
    return a_max < 0.50 && (a_max - a_min) < 0.08;
}

// Detects horizontal full-width black cinematic letterbox bars (both solid and fading in/out)
// while leaving centered subtitles and opaque full-screen menus (`mid.a >= 0.50`) intact.
bool is_letterbox_bar(float2 ui_uv, float4 h)
{
    if (h.a <= 0.05 || max(h.r, max(h.g, h.b)) >= 0.025)
        return false;
    float4 pl0 = ui_tex.SampleLevel(lin_clamp, float2(0.08, ui_uv.y), 0.0);
    float4 pl1 = ui_tex.SampleLevel(lin_clamp, float2(0.28, ui_uv.y), 0.0);
    float4 pl2 = ui_tex.SampleLevel(lin_clamp, float2(0.36, ui_uv.y), 0.0);
    float4 pr0 = ui_tex.SampleLevel(lin_clamp, float2(0.64, ui_uv.y), 0.0);
    float4 pr1 = ui_tex.SampleLevel(lin_clamp, float2(0.72, ui_uv.y), 0.0);
    float4 pr2 = ui_tex.SampleLevel(lin_clamp, float2(0.92, ui_uv.y), 0.0);
    float4 mid = ui_tex.SampleLevel(lin_clamp, float2(0.50, 0.50), 0.0);
    bool left_blk  = (pl0.a > 0.05 && max(pl0.r, max(pl0.g, pl0.b)) < 0.025)
                  || (pl1.a > 0.05 && max(pl1.r, max(pl1.g, pl1.b)) < 0.025)
                  || (pl2.a > 0.05 && max(pl2.r, max(pl2.g, pl2.b)) < 0.025);
    bool right_blk = (pr0.a > 0.05 && max(pr0.r, max(pr0.g, pr0.b)) < 0.025)
                  || (pr1.a > 0.05 && max(pr1.r, max(pr1.g, pr1.b)) < 0.025)
                  || (pr2.a > 0.05 && max(pr2.r, max(pr2.g, pr2.b)) < 0.025);
    return left_blk && right_blk && mid.a < 0.50;
}

uint land_index(int e, int col, int row)
{
    return LAND_HEAD + (uint)row * (2u * eye_w) + (uint)e * eye_w + (uint)col;
}

float2 baseline_vec()
{
    return float2(cos(roll_rad), -sin(roll_rad));
}

int2 texel_at(float2 q)
{
    return clamp(int2(q / float2(sx, sy)), int2(0, 0), int2((int)rw - 1, (int)rh - 1));
}

float afw_z(float d)
{
    float standard = near_z * far_z / max(far_z - d * (far_z - near_z), 1e-6);
    return (flags & F_DEPTH_INVERTED) != 0u ? near_z / max(d, 1e-6) : standard;
}

// Invert the fresh-to-other-eye disparity, then follow the game's backward
// flow into the actual previous eye. Flow already includes the eye offset
// and camera rotation. Never apply the stale quaternion a second time.
void afw_gather(int e, inout float2 q, inout int source_eye)
{
    float2 size = float2(src_w, src_h);
    float baseline_px = (e == 0 ? -1.0 : 1.0) * afw_baseline * size.x / (2.0 * tw);
    float2 fresh = q;
    [unroll]
    for (int i = 0; i < 2; ++i)
    {
        float z = afw_z(dep.Load(int3(texel_at(fresh), 0)));
        fresh.x = q.x + clamp(baseline_px / z, -0.15 * size.x, 0.15 * size.x);
    }
    int2 p = texel_at(fresh);
    float z = afw_z(dep.Load(int3(p, 0)));
    // No fresh correspondence at a stereo occlusion or outside the frustum.
    if (any(fresh < 0) || any(fresh >= size)) return;
    if (abs(fresh.x - q.x - baseline_px / z) > 2.0)
    {
        if ((flags & F_HYBRID) == 0u) return;
        // A disparity discontinuity can make the inverse lookup jump between
        // near and far surfaces. Keep the actual other eye where it has a
        // matching background. Otherwise borrow the far side of this edge.
        float oldZ=afw_z(old_dep.Load(int3(texel_at(q),0)));
        float2 donor=fresh;
        float farZ=z;
        [unroll] for(int j=0;j<4;j++) {
            float2 probe=clamp(lerp(q,fresh,float(j)/3.0),0,size-1);
            float wz=afw_z(dep.Load(int3(texel_at(probe),0)));
            if(wz>farZ) {farZ=wz; donor=probe;}
        }
        if(oldZ<0.88*farZ && abs(donor.x-q.x-baseline_px/farZ)<12.0) {
            source_eye=1-e;
            q=donor;
        }
        return;
    }

    // AER uses the two Depth 3D-only offsets for the full-precision XY motion scale.
    float2 flow = motion_tex.Load(int3(p, 0)).xy * float2(conv_px, aim_shift) * float2(sx, sy);
    float2 prev = fresh + flow;
    if (all(isfinite(flow)) && all(abs(flow) < size * 0.25) && all(prev >= 0) && all(prev < size))
    {
        float old_z = afw_z(old_dep.Load(int3(texel_at(prev), 0)));
        if (abs(old_z - z) < max(0.05, 0.12 * z) && dot(flow, flow) > 0.0001)
        {
            q = prev;
            return;
        }
    }
    // A newly visible surface has no usable history. Sample current color.
    source_eye = 1 - e;
    q = fresh;
}

// Soft compression knee above 72% of `cap`: keeps mid/far stereo physically linear while
// preserving relative 3D thickness on very close objects (hands, fingers, weapon grips,
// steering wheels) instead of flattening everything closer than `k / cap` into a cutout.
float soft_cap_disparity(float raw_d)
{
    if (raw_d <= 0.0)
        return 0.0;
    float knee = cap * 0.72;
    if (raw_d <= knee)
        return raw_d;
    float room = max(cap - knee, 1e-4);
    float ex = raw_d - knee;
    return knee + room * (ex / (ex + room));
}

// Reversed-Z (the title default): z = near / d, so k / z = k * d / near.
// Standard-Z fallback: linearize from [0, 1] using near_z, far_z.
// Reads the exact center depth texel rather than dilating a 2x2 foreground max:
// dilating max depth fattens silhouettes by ~1.7x output pixels at Balanced scale,
// dragging foreground disparity onto background pixels and causing halo/double edges.
float texel_disparity(int2 r)
{
    if ((flags & F_FLAT) != 0u || k <= 0.0)
        return 0.0;
    int2 last = int2((int)rw - 1, (int)rh - 1);
    int2 r0 = clamp(r, int2(0, 0), last);
    float d = dep.Load(int3(r0, 0)).x;
    if ((flags & F_DEPTH_INVERTED) != 0u)
    {
        if (d <= 1e-7)
            return 0.0;
        return soft_cap_disparity(k * d / max(near_z, 1e-4));
    }
    else
    {
        if (d >= 0.999999)
            return 0.0;
        float denom = max(far_z - d * (far_z - near_z), 1e-4);
        float z = (near_z * far_z) / denom;
        return soft_cap_disparity(k / max(z, near_z));
    }
}

float4 frame_at(float2 q)
{
    float2 uv = q / float2((float)src_w, (float)src_h);
    return src.SampleLevel(lin_clamp, uv, 0.0);
}

float4 fetch_src(int2 p)
{
    int2 q = clamp(p, int2(0, 0), int2((int)src_w - 1, (int)src_h - 1));
    return src.Load(int3(q, 0));
}

// VIVR's edge-guided disparity lookup from phase 0's dmap.
float disparity_at(float2 q)
{
    if ((flags & F_FLAT) != 0u || k <= 0.0)
        return 0.0;
    if ((flags & F_EDGE_GUIDE) == 0u)
        return dmap_srv.Load(int3(texel_at(q), 0)).x;

    float2 s = float2(sx, sy);
    float2 g = q / s - 0.5;
    int2 i = int2(floor(g));
    int2 last = int2((int)rw - 1, (int)rh - 1);
    int2 t0 = clamp(i, int2(0, 0), last);
    int2 t1 = clamp(i + int2(1, 0), int2(0, 0), last);
    int2 t2 = clamp(i + int2(0, 1), int2(0, 0), last);
    int2 t3 = clamp(i + int2(1, 1), int2(0, 0), last);

    float d0 = dmap_srv.Load(int3(t0, 0)).x;
    float d1 = dmap_srv.Load(int3(t1, 0)).x;
    float d2 = dmap_srv.Load(int3(t2, 0)).x;
    float d3 = dmap_srv.Load(int3(t3, 0)).x;
    float dmax = max(max(d0, d1), max(d2, d3));
    float dmin = min(min(d0, d1), min(d2, d3));
    float2 f = g - float2(i);
    if (dmax - dmin <= 0.5)
        return lerp(lerp(d0, d1, f.x), lerp(d2, d3, f.x), f.y);

    float3 c  = fetch_src(int2(q)).rgb;
    float3 e0 = fetch_src(int2((float2(t0) + 0.5) * s)).rgb - c;
    float3 e1 = fetch_src(int2((float2(t1) + 0.5) * s)).rgb - c;
    float3 e2 = fetch_src(int2((float2(t2) + 0.5) * s)).rgb - c;
    float3 e3 = fetch_src(int2((float2(t3) + 0.5) * s)).rgb - c;
    float2 o0 = float2(t0) - g, o1 = float2(t1) - g, o2 = float2(t2) - g, o3 = float2(t3) - g;

    float s0 = dot(e0, e0) + 0.02 * dot(o0, o0);
    float s1 = dot(e1, e1) + 0.02 * dot(o1, o1);
    float s2 = dot(e2, e2) + 0.02 * dot(o2, o2);
    float s3 = dot(e3, e3) + 0.02 * dot(o3, o3);

    float best = s0, bd = d0;
    if (s1 < best) { best = s1; bd = d1; }
    if (s2 < best) { best = s2; bd = d2; }
    if (s3 < best) { bd = d3; }
    return bd;
}

// Late Hands: read the pair of pictures that was really drawn, not one in between.
static bool from_real = false;

float4 frame_at_eye(int e, float2 p)
{
    float2 uv = p / float2((float)src_w, (float)src_h);
    if (from_real)
        return e == 0 ? real_l.SampleLevel(lin_clamp, uv, 0.0) : real_r.SampleLevel(lin_clamp, uv, 0.0);
    if ((flags & F_AER) != 0u && e == 1)
        return src_r.SampleLevel(lin_clamp, uv, 0.0);
    return src.SampleLevel(lin_clamp, uv, 0.0);
}

// 9-tap Catmull-Rom filter (same weights as VIVR vrstereo.comp).
float4 catmull_rom_eye(int e, float2 q)
{
    float2 size = float2((float)src_w, (float)src_h);
    float2 p = q - 0.5;
    float2 tc = floor(p) + 0.5;
    float2 f = p - floor(p);
    float2 w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    float2 w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    float2 w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    float2 w3 = f * f * (-0.5 + 0.5 * f);
    float2 w12 = w1 + w2;
    float2 a = (tc - 1.0) / size;
    float2 b = (tc + w2 / w12) / size;
    float2 d = (tc + 2.0) / size;

    [branch] if (from_real)
    {
        float2 at[3] = { a, b, d }, by[3] = { w0, w12, w3 };
        float4 sum = 0.0;
        [unroll]
        for (int i = 0; i < 9; ++i)
        {
            float2 uv = float2(at[i % 3].x, at[i / 3].y);
            sum += (e == 0 ? real_l.SampleLevel(lin_clamp, uv, 0.0) : real_r.SampleLevel(lin_clamp, uv, 0.0)) * by[i % 3].x * by[i / 3].y;
        }
        return saturate(sum);
    }
    if ((flags & F_AER) != 0u && e == 1)
    {
        float4 r = (src_r.SampleLevel(lin_clamp, float2(a.x, a.y), 0.0) * w0.x +
                    src_r.SampleLevel(lin_clamp, float2(b.x, a.y), 0.0) * w12.x +
                    src_r.SampleLevel(lin_clamp, float2(d.x, a.y), 0.0) * w3.x) * w0.y;
        r += (src_r.SampleLevel(lin_clamp, float2(a.x, b.y), 0.0) * w0.x +
              src_r.SampleLevel(lin_clamp, float2(b.x, b.y), 0.0) * w12.x +
              src_r.SampleLevel(lin_clamp, float2(d.x, b.y), 0.0) * w3.x) * w12.y;
        r += (src_r.SampleLevel(lin_clamp, float2(a.x, d.y), 0.0) * w0.x +
              src_r.SampleLevel(lin_clamp, float2(b.x, d.y), 0.0) * w12.x +
              src_r.SampleLevel(lin_clamp, float2(d.x, d.y), 0.0) * w3.x) * w3.y;
        return saturate(r);
    }

    float4 r = (src.SampleLevel(lin_clamp, float2(a.x, a.y), 0.0) * w0.x +
                src.SampleLevel(lin_clamp, float2(b.x, a.y), 0.0) * w12.x +
                src.SampleLevel(lin_clamp, float2(d.x, a.y), 0.0) * w3.x) * w0.y;
    r += (src.SampleLevel(lin_clamp, float2(a.x, b.y), 0.0) * w0.x +
          src.SampleLevel(lin_clamp, float2(b.x, b.y), 0.0) * w12.x +
          src.SampleLevel(lin_clamp, float2(d.x, b.y), 0.0) * w3.x) * w12.y;
    r += (src.SampleLevel(lin_clamp, float2(a.x, d.y), 0.0) * w0.x +
          src.SampleLevel(lin_clamp, float2(b.x, d.y), 0.0) * w12.x +
          src.SampleLevel(lin_clamp, float2(d.x, d.y), 0.0) * w3.x) * w3.y;
    return saturate(r);
}

float4 frame_fine_eye(int e, float2 q, float2 spp)
{
    // Footprint-aware supersampling (up to 4x4) when multiple source pixels fall inside
    // one headset eye pixel (wide FOV edges or high resolutions), eliminating shimmer.
    float m = max(spp.x, spp.y);
    if (m > 1.25)
    {
        uint n = (uint)clamp(ceil(m), 2.0, 4.0);
        float4 acc = 0.0;
        float inv_n = 1.0 / (float)n;
        [loop]
        for (uint j = 0; j < n; ++j)
        {
            [loop]
            for (uint i = 0; i < n; ++i)
            {
                float2 o = (float2((float)i + 0.5, (float)j + 0.5) * inv_n - 0.5) * spp;
                acc += frame_at_eye(e, q + o);
            }
        }
        return acc * (inv_n * inv_n);
    }
    if ((flags & F_CATMULL_ROM) != 0u)
    {
        // Guard Catmull-Rom against ringing across depth silhouettes in Depth 3D mode.
        if ((flags & (F_FLAT | F_AER)) == 0u && k > 0.0)
        {
            float dc = dmap_srv.Load(int3(texel_at(q), 0)).x;
            float dg = max(
                max(
                    abs(dmap_srv.Load(int3(texel_at(q + float2(1.5, 0.0)), 0)).x - dc),
                    abs(dmap_srv.Load(int3(texel_at(q - float2(1.5, 0.0)), 0)).x - dc)
                ),
                max(
                    abs(dmap_srv.Load(int3(texel_at(q + float2(0.0, 1.5)), 0)).x - dc),
                    abs(dmap_srv.Load(int3(texel_at(q - float2(0.0, 1.5)), 0)).x - dc)
                )
            );
            if (dg > 1.5)
                return frame_at_eye(e, q);
        }
        return catmull_rom_eye(e, q);
    }
    return frame_at_eye(e, q);
}

// HDR PQ (SMPTE ST 2084, BT.2020) -> SDR sRGB (BT.709), ported from VIVR.
float3 hdr_to_sdr(float3 e)
{
    const float m1 = 0.1593017578125;
    const float m2 = 78.84375;
    const float c1 = 0.8359375;
    const float c2 = 18.8515625;
    const float c3 = 18.6875;
    float3 p = pow(saturate(e), 1.0 / m2);
    float3 l = (10000.0 / max(white_nits, 80.0)) * pow(max(p - c1, 0.0) / max(c2 - c3 * p, 1e-6), 1.0 / m1);
    float3x3 bt2020_to_709 = float3x3(
         1.6605, -0.5876, -0.0728,
        -0.1246,  1.1329, -0.0083,
        -0.0182, -0.1006,  1.1187
    );
    l = max(mul(bt2020_to_709, l), 0.0);
    float m = max(l.r, max(l.g, l.b));
    if (m > 0.75)
        l *= (0.75 + 0.25 * (m - 0.75) / (0.25 + (m - 0.75))) / m;
    float3 lo = 12.92 * l;
    float3 hi = 1.055 * pow(max(l, 1e-6), 1.0 / 2.4) - 0.055;
    return lerp(lo, hi, step(0.0031308, l));
}

void write_eye(int e, uint2 p, float4 c)
{
    if (e == 0)
        eye_l[p] = c;
    else
        eye_r[p] = c;
}

// ---------------------------------------------------------------------------
// Phase 0: Splat depth texels into per-eye `land` occlusion buffer + `dmap`.
// ---------------------------------------------------------------------------
[numthreads(8, 8, 1)]
void CS_Splat(uint3 tid : SV_DispatchThreadID)
{
    if (tid.x >= rw || tid.y >= rh)
        return;

    int2 r = int2(tid.xy);
    float d = texel_disparity(r);
    dmap_uav[tid.xy] = d;
    if (d < 1.0)
        return;

    uint bits = tag_hi | min((uint)(d * 128.0), 0xffffu);
    float2 f0 = float2(r) * float2(sx, sy);
    float2 f1 = f0 + float2(sx, sy);
    float e2s = (float)src_w / (float)eye_w;
    float2 s2c = float2((float)eye_w / (float)src_w, (float)eye_h / (float)src_h);
    float2 bl = baseline_vec() * e2s;

    [unroll]
    for (int e = 0; e < 2; ++e)
    {
        float2 sh = eye_fac(e) * (d - conv_px) * bl;
        if (texel_disparity(texel_at((f0 + f1) * 0.5 + sh)) >= d - 0.5)
            continue;
        float2 a = (f0 + sh) * s2c;
        float2 b = (f1 + sh) * s2c - 0.001;
        int c0 = max((int)floor(a.x), 0);
        int c1 = min((int)floor(b.x), (int)eye_w - 1);
        int r0 = max((int)floor(a.y), 0);
        int r1 = min((int)floor(b.y), (int)eye_h - 1);
        for (int row = r0; row <= r1; ++row)
        {
            for (int col = c0; col <= c1; ++col)
            {
                uint prev;
                InterlockedMax(land[land_index(e, col, row)], bits, prev);
            }
        }
    }
}

float3 q_rotate(float4 q, float3 v)
{
    float3 t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}

// ---------------------------------------------------------------------------
// Phase 1: Stereo warp per eye pixel into `eye_l` / `eye_r`.
// ---------------------------------------------------------------------------
float2 translated_sample(int e, float2 q0, float2 q)
{
    // AFW already aligns the pair. Translating it again with just the fresh
    // eye's depth duplicates silhouettes and shifts repeated frames as they age.
    // Keep rotational OpenXR timewarp and the legacy non-AFW stereo path.
    if ((flags & (F_AER | F_AFW)) == F_AER)
    {
        float3 asw_d = (e == 0) ? float3(asw_lx, asw_ly, asw_lz) : float3(asw_rx, asw_ry, asw_rz);
        if ((abs(asw_d.x) + abs(asw_d.y) + abs(asw_d.z)) > 1e-4)
        {
            float tx = ((q0.x / (float)src_w) - 0.5) * (2.0 * tw);
            float ty = (0.5 - (q0.y / (float)src_h)) * (2.0 * th);
            int2 dtc = texel_at(q0);
            float raw_d = dep.Load(int3(dtc, 0));
            float z;
            if ((flags & F_DEPTH_INVERTED) != 0u)
                z = (raw_d > 1e-6) ? (near_z / raw_d) : 10000.0;
            else
                z = (raw_d < 0.999999) ? (near_z * far_z / max(far_z - raw_d * (far_z - near_z), 1e-5)) : 10000.0;
            z = clamp(z, near_z, 10000.0);
            float z_s = max(z + asw_d.z, near_z);
            tx = (tx * z + asw_d.x) / z_s;
            ty = (ty * z + asw_d.y) / z_s;
            float2 q_asw = float2((0.5 + tx / (2.0 * tw)) * (float)src_w,
                                  (0.5 - ty / (2.0 * th)) * (float)src_h);
            float2 d_asw = clamp(q_asw - q0, float2(-96.0, -96.0), float2(96.0, 96.0));
            q = q0 + d_asw;
        }
    }
    return q;
}

// Late Head Warp. The picture was drawn from where the eyes were, and is shown from where they are.
// A point seen along `wr` (this eye now, turned into the drawn head's axes) at inverse distance `w`
// lies along `wr + shift * w` for the drawn eye. The scene depth there tells whether it is the
// surface on show: walk from near to far and take the first surface met.
float2 late_pixel(float3 dir)
{
    float2 t = float2(dir.x, -dir.y) / max(-dir.z, 1e-4);
    return (t / float2(tw, th) + 1.0) * 0.5 * float2((float)src_w, (float)src_h);
}

// The way `dir` to a point at inverse distance `w`, seen from the pair of pictures that the depth
// belongs to.
static bool in_pair = false;
float3 late_pair(float3 dir, float w)
{
    return in_pair ? dir : q_rotate(float4(asw_qr_x, asw_qr_y, asw_qr_z, asw_qr_w), dir + float3(k, cap, conv_px) * w);
}

// The same for the depth of the scene (`dep`, `old_dep`), which may be the drawn picture's own.
float3 late_seen(float3 dir, float w)
{
    return (flags & F_LATE_OWN) != 0u ? dir : late_pair(dir, w);
}

// Inverse scene distance along `dir`, which the drawn picture sees at `w`. An in-between picture
// without a depth of its own borrows that of the pair after it, whose head had turned (`asw_qr`) and
// moved a little further (`k`, `cap`, `conv_px`: from there to the drawn head, in the drawn head's axes).
static const uint HAND_ROWS = 62u;
static const uint HAND_LIMBS = 54u, BODY_LIMBS = 20u;
cbuffer Hands : register(b1)
{
    float4 hand_rows[2u * HAND_ROWS];
    // How many limbs of the hands there are, how many of the rest of the body, and bits: what each hand
    // holds, and whether that is a bottle, and how many of the hands' limbs are the left one's. Then in
    // the axes of the pair's camera:
    float4 skin;
    float4 skin_wrists[2];     // w: whether there is that hand
    float4 skin_things[6];     // the box of what each holds
    float4 skin_bottles[8];    // body and neck of each, as limbs
    float4 skin_limbs[2u * (HAND_LIMBS + BODY_LIMBS)]; // both ends, and how thick it is there
    // `backdrop.rs`. x: bits, 1 the background is remembered, 2 from before this pair too, 4 what is near
    // goes along with the seat. z, w: the tangents to the edges of the pair before. Then for each eye:
    float4 back_has;
    float4 back_past[6];       // from the pair to the one before, in the world
    float4 back_ride[6];       // the same for what goes along with the seat
    float4 back_pair[6];       // from the drawn picture to the pair, in the world
};
bool has_back() { return ((uint)back_has.x & 1u) != 0u; }
bool back_rides() { return ((uint)back_has.x & 4u) != 0u; }
bool has_classes() { return hand_rows[56].w > 0.5; }
// How far the texels of the depth were off for this picture (texels), which the picture itself is not.
float2 hand_jitter(int e) { return e == 0 ? hand_rows[58].xy : hand_rows[58].zw; }

// Whether the way `d` passes a forearm's elbow. What goes on past it stays where the picture has it, and
// is no background either.
static const uint HAND_ELBOW = 9u;  // and in w the picture's edge that cuts the forearm off (0: none, bottom, top, left, right), 8 times the right eye's added
bool by_elbow(int e, float3 d)
{
    bool by = false;
    [unroll]
    for (uint i = 0u; i < 2u; ++i)
    {
        // A hand that is not there has nothing in its rows.
        float3 elbow = hand_rows[i * HAND_ROWS + HAND_ELBOW].xyz;
        float3 at = elbow - float3((e == 0 ? -0.5 : 0.5) * afw_baseline, 0.0, 0.0);
        by = by || (any(elbow != 0.0) && length(at - d * max(dot(at, d) / dot(d, d), 0.05)) < 0.14);
    }
    return by;
}

// x: the scene's, y: that of the point at `w` in the same axes. The nearest of the four texels
// around it: a near surface keeps the soft fringe that the picture has around it.
float2 late_inverse(int e, float3 dir, float w)
{
    float3 p = late_seen(dir, w);
    float ahead = max(-p.z, 1e-4);
    // The title may draw into a corner of a larger texture. Stay on the texels it drew.
    uint dw, dh;
    if (in_pair) pair_l.GetDimensions(dw, dh); else dep.GetDimensions(dw, dh);
    float2 drawn = float2((float)rw, (float)rh);
    float2 uv = clamp((float2(p.x, -p.y) / (ahead * float2(tw, th)) * 0.5 + 0.5) * drawn, 0.5, drawn - 0.51)
        / float2((float)dw, (float)dh);
    float4 d;
    [branch] if (in_pair) d = e == 0 ? pair_l.Gather(lin_clamp, uv) : pair_r.Gather(lin_clamp, uv);
    else d = e == 0 ? dep.Gather(lin_clamp, uv) : old_dep.Gather(lin_clamp, uv);
    float d_near = (flags & F_DEPTH_INVERTED) != 0u ? max(max(d.x, d.y), max(d.z, d.w))
                                                    : min(min(d.x, d.y), min(d.z, d.w));
    return float2(1.0 / afw_z(d_near), w / ahead);
}

// The same of the people in the picture alone (`CS_People`). `margin`: with the hairs and a little
// around them, which is where to look for what a hand that has gone left behind. `who`: 0 the left
// hand with what it holds, 1 the right one, EITHER.
static const uint EITHER = 2u;
float2 hand_inverse(int e, float3 dir, float w, bool margin, uint who)
{
    float3 p = late_pair(dir, w);
    float ahead = max(-p.z, 1e-4);
    uint pw, ph;
    person_tex.GetDimensions(pw, ph);
    float2 drawn = float2((float)rw, (float)rh);
    float2 at = clamp((float2(p.x, -p.y) / (ahead * float2(tw, th)) * 0.5 + 0.5) * drawn - hand_jitter(e), 0.5, drawn - 0.51);
    at = (at + float2(e == 0 ? 0.0 : drawn.x, 0.0)) / float2((float)pw, (float)ph);
    float4 d;
    [branch] if (margin)
        d = person_tex.GatherGreen(lin_clamp, at);
    else
        d = abs(person_tex.GatherRed(lin_clamp, at));
    // Without the skeleton nobody knows whose it is.
    [branch] if (who != EITHER && skin.x > 0.5)
        d = (f32tof16(d) & 1u) == who ? d : 0.0;
    return float2(max(max(d.x, d.y), max(d.z, d.w)), w / ahead);
}

float3 eye_ray(float2 q)
{
    float2 t = (q / float2((float)src_w, (float)src_h) * 2.0 - 1.0) * float2(tw, th);
    return float3(t.x, -t.y, -1.0);
}

// How much of the pixel at `q` of the real picture is a hand at the inverse distance `w`. The depth's
// texels are larger than the picture's and only know all or nothing, so its edge goes by the color:
// where it is between that of the hand a little further in and that of what is beside it.
// Beside a finger is often the rest of the hand, a weapon or the player's own body a little further
// back. There nothing shines through: what is under it all lies behind both.
// `own`: the color without what is beside it.
float hand_share(int e, float2 q, float w, float4 c, out float4 own)
{
    static const int2 AROUND[8] = { int2(2, 0), int2(-2, 0), int2(0, 2), int2(0, -2), int2(1, 1), int2(-1, 1), int2(1, -1), int2(-1, -1) };
    int2 drawn = int2((int)rw, (int)rh);
    float2 texel = float2((float)src_w, (float)src_h) / float2(drawn), at = q / texel - hand_jitter(e);
    float2 inward = 0.0;
    float solid = 0.0;
    own = c;
    uint pw, ph;
    person_tex.GetDimensions(pw, ph);
    float2 middle = clamp(at, 0.5, float2(drawn) - 0.51) + float2((float)(e * drawn.x), 0.0);
    // Well inside.
    if (all(person_tex.GatherRed(lin_clamp, middle / float2((float)pw, (float)ph)) > 0.85 * w))
        return 1.0;
    [unroll]
    for (int i = 0; i < 8; ++i)
    {
        int2 p = clamp((int2)floor(at + 0.7 * float2(AROUND[i])), 0, drawn - 1);
        float there = person_tex.Load(int3(p.x + e * drawn.x, p.y, 0)).x;
        solid += there > 0.5 * w ? 0.125 : 0.0;
        inward += there > 0.5 * w ? 0.125 * float2(AROUND[i]) : 0.0;
    }
    if (solid > 0.99 || dot(inward, inward) < 1e-4)
        return solid > 0.3 ? 1.0 : 0.0;
    inward = normalize(inward) * texel;
    float4 hand = frame_at_eye(e, q + 1.8 * inward), beside = frame_at_eye(e, q - 2.4 * inward);
    // What is right behind the edge tells more than what is next to it.
    [branch] if (has_back() && !by_elbow(e, eye_ray(q)))
    {
        int3 behind = int3(clamp((int2)floor(q), 0, int2((int)src_w, (int)src_h) - 1) + int2(e * (int)src_w, 0), 0);
        beside = back_inv.Load(behind) > 0.0 ? back_tex.Load(behind) : beside;
    }
    float3 apart = hand.rgb - beside.rgb;
    float much = dot(apart, apart), share = saturate(dot(c.rgb - beside.rgb, apart) / max(much, 1e-5));
    float rough = smoothstep(0.25, 0.75, solid);
    share = lerp(rough, share, smoothstep(0.003, 0.02, much));
    share = clamp(share, saturate(3.0 * solid - 1.9), saturate(4.0 * solid - 0.1));
    own = lerp(hand, c, smoothstep(0.5, 1.0, share));
    return share;
}

// ---------------------------------------------------------------------------
// The nearest there is around each 16x16 texels of the depth (inverse distance), so that Late Head
// Warp only searches where something can be. In `dmap`, which only Depth 3D uses otherwise: the
// tiles of the left eye beside those of the right, and below them the same with all their neighbours.
// ---------------------------------------------------------------------------
static const uint TILE = 16u;
uint2 tiles() { return (uint2(rw, rh) + TILE - 1u) / TILE; }

[numthreads(8, 8, 1)]
void CS_Tiles(uint3 tid : SV_DispatchThreadID)
{
    uint2 n = tiles();
    if (tid.x >= 2u * n.x || tid.y >= n.y)
        return;
    bool right = tid.x >= n.x, inverted = (flags & F_DEPTH_INVERTED) != 0u;
    uint2 at = uint2(right ? tid.x - n.x : tid.x, tid.y) * TILE;
    uint dw, dh;
    dep.GetDimensions(dw, dh);
    float best = inverted ? 0.0 : 1.0;
    [loop]
    for (uint i = 0u; i < 64u; ++i)
    {
        float2 uv = min(float2(at + 2u * uint2(i % 8u, i / 8u) + 1u), float2((float)rw, (float)rh) - 1.0) / float2((float)dw, (float)dh);
        float4 d = right ? old_dep.Gather(lin_clamp, uv) : dep.Gather(lin_clamp, uv);
        best = inverted ? max(best, max(max(d.x, d.y), max(d.z, d.w))) : min(best, min(min(d.x, d.y), min(d.z, d.w)));
        // Hands look for themselves in the pair.
        [branch] if ((flags & F_LATE_OWN) != 0u)
        {
            uint pw, ph;
            pair_l.GetDimensions(pw, ph);
            uv *= float2((float)dw, (float)dh) / float2((float)pw, (float)ph);
            d = right ? pair_r.Gather(lin_clamp, uv) : pair_l.Gather(lin_clamp, uv);
            best = inverted ? max(best, max(max(d.x, d.y), max(d.z, d.w))) : min(best, min(min(d.x, d.y), min(d.z, d.w)));
        }
    }
    dmap_uav[tid.xy] = 1.0 / afw_z(best);
}

[numthreads(8, 8, 1)]
void CS_TilesWide(uint3 tid : SV_DispatchThreadID)
{
    int2 n = (int2)tiles();
    if ((int)tid.x >= 2 * n.x || (int)tid.y >= n.y)
        return;
    int side = (int)tid.x >= n.x ? n.x : 0;
    float best = 0.0;
    [unroll]
    for (int i = 0; i < 9; ++i)
    {
        int2 at = clamp(int2((int)tid.x - side, (int)tid.y) + int2(i % 3, i / 3) - 1, 0, n - 1);
        best = max(best, dmap_uav[uint2(at.x + side, at.y)]);
    }
    dmap_uav[uint2(tid.x, tid.y + (uint)n.y)] = best;
}

// The people in the picture, once for each pair: the inverse distance of each texel, 0 if it shows
// something else. A hand looks for itself there: the title marks people with their sleeves and what
// is attached to them, such as a weapon or the phone, so that a wall, a dashboard or a table that
// the hand comes close to stays where it is. Without the title's classes everything counts.
// x: of what is solid. Single hairs stand out past the skin with gaps between them, through which
// the background would go along. Right beside it is its negative, if nothing nearer is there: the
// edge the picture has lies somewhere between the two. y: with the hairs and a margin around it all.
uint kind_at(int e, int2 at) { return !has_classes() ? 1u : (e == 0 ? class_l.Load(int3(at, 0)).y : class_r.Load(int3(at, 0)).y) & 7u; }

// How far a place is outside a limb.
float off_limb(float3 p, float4 a, float4 b)
{
    float3 way = b.xyz - a.xyz, d = p - a.xyz;
    float s = saturate(dot(d, way) / max(dot(way, way), 1e-8));
    return length(d - s * way) - lerp(a.w, b.w, s);
}
// Where the way `d` from `o` meets a limb: how far ahead, or 0.
float meets_limb(float3 o, float3 d, float4 a, float4 b)
{
    float3 way = b.xyz - a.xyz, from = o - a.xyz;
    float ww = max(dot(way, way), 1e-8), wd = dot(way, d), dd = dot(d, d), wf = dot(way, from), df = dot(d, from);
    float s = saturate((dd * wf - wd * df) / max(ww * dd - wd * wd, 1e-8));
    float t = (s * wd - df) / dd;
    float3 apart = from + t * d - s * way;
    float r = lerp(a.w, b.w, s), left = r * r - dot(apart, apart);
    return left <= 0.0 || t <= 0.0 ? 0.0 : t - sqrt(left / max(dd - wd * wd / ww, 0.1 * dd));
}
// With which hand what the pair shows at `p`, somebody's, goes along (0 left, 1 right): fingers, palm
// and forearm by where their bones are, a weapon or the like by its box. Not (-1) the player's leg
// that the hand is before, nor somebody else. Close to the body the bones decide narrowly, for both
// are there.
int goes_along(float3 p)
{
    uint hands = 2u * (uint)skin.x, rest = hands + 2u * (uint)skin.y, things = (uint)skin.z;
    if (rest == 0u)
        return 0;
    bool held = false, inside = false, near_one = false;
    uint by = 0u;
    [unroll]
    for (uint k = 0u; k < 2u; ++k)
    {
        near_one = near_one || (skin_wrists[k].w > 0.5 && length(p - skin_wrists[k].xyz) < 0.5);
        float4 q = float4(p, 1.0);
        float3 x = skin_things[3u * k].xyz, y = skin_things[3u * k + 1u].xyz, z = skin_things[3u * k + 2u].xyz;
        float3 off = abs(float3(dot(skin_things[3u * k], q), dot(skin_things[3u * k + 1u], q), dot(skin_things[3u * k + 2u], q)));
        bool there = (things >> k & 1u) != 0u;
        by = there && all(off < 1.0) ? k : by;
        held = held || (there && all(off < 1.0));
        inside = inside || (there && all(off < max(0.4, 1.0 - 0.018 * sqrt(float3(dot(x, x), dot(y, y), dot(z, z))))));
    }
    if (!near_one && !held)
        return -1;
    uint left = 2u * (uint)skin.w;
    float body = 1e3;
    [loop]
    for (uint i = hands; i < rest; i += 2u)
        body = min(body, off_limb(p, skin_limbs[i], skin_limbs[i + 1u]));
    // Clothes stand out from the body's lines, wide trousers most of all: close to it only what is
    // within the thing itself goes along, not what is in the room around it.
    if (held && body > (inside ? 0.015 : 0.06))
    {
        // The other hand may be right at it: a finger on the phone, a hand below a rifle.
        uint other = 1u - by, first = other == 0u ? 0u : left, last = other == 0u ? left : hands;
        [branch] if (skin_wrists[other].w > 0.5)
        {
            [loop]
            for (uint n = first; n < last; n += 2u)
                // The elbow and the forearm come first, whose flesh is thicker than the lines say.
                if (off_limb(p, skin_limbs[n], skin_limbs[n + 1u]) < (n < first + 4u ? 0.02 : 0.008))
                    return (int)other;
        }
        return (int)by;
    }
    float2 hand = 1e3;
    [loop]
    for (uint j = 0u; j < hands; j += 2u)
    {
        float off = off_limb(p, skin_limbs[j], skin_limbs[j + 1u]);
        hand = min(hand, j < left ? float2(off, 1e3) : float2(1e3, off));
    }
    return min(hand.x, hand.y) < clamp(0.6 * body, 0.006, 0.035) ? (hand.x < hand.y ? 0 : 1) : -1;
}
// The inverse distance that the pair has at a texel.
float pair_at(int e, int2 at) { return 1.0 / afw_z(e == 0 ? pair_l.Load(int3(at, 0)) : pair_r.Load(int3(at, 0))); }
// The way to a texel of the pair (1 m ahead), from its eye.
float3 pair_way(int e, int2 at)
{
    float2 t = ((float2(at) + 0.5 + hand_jitter(e)) / float2((float)rw, (float)rh) * 2.0 - 1.0) * float2(tw, th);
    return float3(t.x, -t.y, -1.0);
}
int goes_along_at(int e, int2 at, float w)
{
    return goes_along(float3((e == 0 ? -0.5 : 0.5) * afw_baseline, 0.0, 0.0) + pair_way(e, at) / max(w, 1e-4));
}
// The hand that it is of goes into the number's last bit, which at arm's length is half a millimetre.
float hand_of(float w, int who) { return f16tof32((f32tof16(w) & ~1u) | (who == 1 ? 1u : 0u)); }

[numthreads(8, 8, 1)]
void CS_People(uint3 tid : SV_DispatchThreadID)
{
    if (tid.x >= 2u * rw || tid.y >= rh)
        return;
    int e = tid.x >= rw ? 1 : 0;
    int2 at = int2((int)tid.x - e * (int)rw, (int)tid.y), n = (int2)tiles();
    int2 last = int2((int)rw, (int)rh) - 1;
    float2 found = 0.0;
    // No hand is further away than an arm reaches.
    [branch] if (dmap_srv.Load(int3((int2)((uint2)at / TILE) + int2(e * n.x, n.y), 0)) >= 0.65)
    {
    static const int2 AROUND[8] = {
        int2(2, 0), int2(-2, 0), int2(0, 2), int2(0, -2), int2(4, 4), int2(-4, 4), int2(4, -4), int2(-4, -4)
    };
        uint own = kind_at(e, at);
        float there = pair_at(e, at);
        int mine = -1, beside = 0, edge = 0;
        [branch] if (own == 1u || own == 5u)
            mine = goes_along_at(e, at, there);
        float here = mine >= 0 ? there : 0.0;
        float solid = own == 1u ? here : 0.0, close_by = 0.0;
        [branch] if (solid <= 0.0)
        {
            uint around = 0u;
            [loop]
            for (int i = 0; i < 8; ++i)
            {
                int2 p = clamp(at + AROUND[i], 0, last);
                uint kind = kind_at(e, p);
                if (kind != 1u && kind != 5u)
                    continue;
                around += kind == 1u ? 1u : 0u;
                float w = pair_at(e, p);
                if (w <= close_by)
                    continue;
                int who = goes_along_at(e, p, w);
                if (who >= 0) { close_by = w; beside = who; }
            }
            solid = own == 5u && around >= 5u ? here : 0.0;
            [branch] if (solid <= 0.0 && max(close_by, here) > 0.0)
            {
                [loop]
                for (int m = 0; m < 9; ++m)
                {
                    int2 p = clamp(at + int2(m % 3, m / 3) - 1, 0, last);
                    if (m == 4 || kind_at(e, p) != 1u)
                        continue;
                    float w = pair_at(e, p);
                    if (-w >= solid)
                        continue;
                    int who = goes_along_at(e, p, w);
                    if (who >= 0) { solid = -w; edge = who; }
                }
                if (there > 0.02 - solid)
                    solid = own == 5u ? solid : 0.0;
            }
        }
        found = float2(hand_of(solid, solid < 0.0 ? edge : mine), here > 0.0 ? hand_of(here, mine) : hand_of(close_by, beside));
    }
    // The depth does not have glass.
    uint bottles = (uint)skin.z >> 2;
    [branch] if (bottles != 0u)
    {
        float3 o = float3((e == 0 ? -0.5 : 0.5) * afw_baseline, 0.0, 0.0), d = pair_way(e, at);
        float there = pair_at(e, at);
        [unroll]
        for (uint b = 0u; b < 4u; ++b)
        {
            float t = (bottles >> (b / 2u) & 1u) != 0u ? meets_limb(o, d, skin_bottles[2u * b], skin_bottles[2u * b + 1u]) : 0.0;
            if (t > 0.05 && 1.0 / t > max(found.x, there))
                found = hand_of(1.0 / t, (int)(b / 2u));
        }
    }
    person_uav[tid.xy] = found;
}

// The texel of a depth that `p` falls on (`late_pair`, `late_seen`).
float2 late_texel(float3 p)
{
    return (float2(p.x, -p.y) / (max(-p.z, 1e-4) * float2(tw, th)) * 0.5 + 0.5) * float2((float)rw, (float)rh);
}
// At least the inverse distance of everything that the way from texel `a` to `b` passes.
float late_most(int e, float2 a, float2 b, float most)
{
    int parts = max((int)ceil(length(b - a) / 32.0), 1);
    if (parts > 10)
        return most;
    int2 n = (int2)tiles();
    float near_one = 0.0;
    [loop]
    for (int i = 0; i < parts; ++i)
    {
        int2 at = clamp((int2)floor(lerp(a, b, ((float)i + 0.5) / (float)parts) / (float)TILE), 0, n - 1);
        near_one = max(near_one, dmap_srv.Load(int3(at.x + e * n.x, at.y + n.y, 0)));
    }
    return min(near_one * 1.03 + 0.01, most);
}

// The same of everything within 15 texels of the texel `at`.
float late_around(int e, float2 at)
{
    int2 n = (int2)tiles(), tile = clamp((int2)floor(at / (float)TILE), 0, n - 1);
    return dmap_srv.Load(int3(tile.x + e * n.x, tile.y + n.y, 0)) * 1.03 + 0.01;
}

// The `w` at which a way meets something of this inverse distance in the depth, where the way is
// `ahead` + `grows` * `w` before it.
float late_met(float inverse, float ahead, float grows)
{
    return inverse * ahead / max(1.0 - inverse * grows, 0.05);
}

// Texels of the depth that a near thing's soft edge takes up in a drawn picture. What is hidden
// behind the thing and what its edge lies on are both mirrored at this distance from it.
static const float SOFT = 2.0;

// Background right beside a near surface that has moved off it by more than a texel (`texel_w`: the
// difference in inverse distance that takes). Generated pictures smear the surface over it, 6 texels
// wide to every side. A drawn one has only the soft edge there, on the side the surface left to:
// against `shift`, the way of the head.
float2 late_clear(int e, float3 dir, float w, float texel_w, float3 shift)
{
    static const float2 AROUND[4] = { float2(1.0, 0.0), float2(-1.0, 0.0), float2(0.0, 1.0), float2(0.0, -1.0) };
    bool smeared = (flags & F_LATE_BETWEEN) != 0u;
    float texel = 2.0 * tw / (float)rw * max(-dir.z, 1e-4);
    float2 away = 0.0;
    [branch] if (smeared)
    {
        [unroll]
        for (int i = 0; i < 4; ++i)
        {
            float beside = late_inverse(e, dir + float3(AROUND[i] * (6.0 * texel), 0.0), w).x;
            if (beside > 1.3 * w + 0.15)
                away -= AROUND[i] * (6.0 * texel * saturate((beside - w) / texel_w * 0.33 - 0.33));
        }
    }
    else
    {
        float2 go = shift.xy - dir.xy * (shift.z / min(dir.z, -1e-4));
        float nearest = SOFT;
        [unroll]
        for (int k = 0; k < 2; ++k)
        {
            float2 axis = k == 0 ? float2(go.x > 0.0 ? -texel : texel, 0.0) : float2(0.0, go.y > 0.0 ? -texel : texel);
            float beside = late_inverse(e, dir + float3(axis * SOFT, 0.0), w).x;
            float left = (beside - w) * abs(k == 0 ? go.x : go.y) / texel;
            [branch] if (beside > 1.3 * w + 0.15 && left > 0.5)
            {
                float inner = 0.0, outer = SOFT;
                [unroll]
                for (int j = 0; j < 3; ++j)
                {
                    float mid = 0.5 * (inner + outer);
                    if (late_inverse(e, dir + float3(axis * mid, 0.0), w).x > 1.3 * w + 0.15) outer = mid; else inner = mid;
                }
                if (outer < nearest) { nearest = outer; away = axis * (-2.0 * (SOFT - outer) * saturate(left - 0.5)); }
            }
        }
    }
    return late_pixel(dir + float3(away, 0.0));
}

// Behind a near thing, where no eye has seen anything: what is beside its nearest edge goes on
// there, mirrored at the edge, and the further in the closer together, or what stands a good way
// off comes up again in pieces. Along the way of the head it would streak where the edge runs nearly
// the same way, as a car's roof does above the windscreen.
// `dir`: where the drawn eye would have seen the hidden point at the inverse distance `w`. Whatever
// is nearer than `most` belongs to the near thing. `skip`: texels beside it that it has a share in.
float2 late_behind(int e, float3 dir, float w, float most, float skip)
{
    // Along the picture's axes only, or the pieces would not fit together.
    static const float2 AXES[4] = { float2(0.0, 1.0), float2(0.0, -1.0), float2(1.0, 0.0), float2(-1.0, 0.0) };
    float texel = 2.0 * tw / (float)rw * max(-dir.z, 1e-4);
    float2 way = 0.0;
    float edge = 0.0, land = 0.0, r = 1.5;
    [loop]
    for (int i = 0; i < 7 && edge == 0.0; ++i)
    {
        float before = i == 0 ? 0.0 : r;
        r *= 2.0;
        [unroll]
        for (int k = 0; k < 4; ++k)
        {
            float2 axis = AXES[k] * texel;
            if (late_inverse(e, dir + float3(axis * r, 0.0), w).x >= most)
                continue;
            float inner = before, outer = r;
            [unroll]
            for (int j = 0; j < 5; ++j)
            {
                float mid = 0.5 * (inner + outer);
                if (late_inverse(e, dir + float3(axis * mid, 0.0), w).x < most) outer = mid; else inner = mid;
            }
            if (edge != 0.0 && outer >= edge)
                continue;
            // A slot too narrow for that is no edge: one would land on the near thing again.
            float goal = outer + outer / (1.0 + outer / 24.0) + skip;
            if (late_inverse(e, dir + float3(axis * goal, 0.0), w).x >= most)
            {
                goal = outer + skip;
                if (late_inverse(e, dir + float3(axis * goal, 0.0), w).x >= most)
                    continue;
            }
            edge = outer;
            land = goal;
            way = axis;
        }
    }
    return late_pixel(dir + float3(way * land, 0.0));
}

// `eye`: the eye whose picture to read, normally `e` itself. `veil` > 0: hidden, blur that wide.
float2 late_sample(int e, float3 wr, inout int eye, inout float veil)
{
    float3 shift = e == 0 ? float3(asw_lx, asw_ly, asw_lz) : float3(asw_rx, asw_ry, asw_rz);
    // Nothing worth stereo is nearer than this (metres).
    static const float NEAREST = 1.0 / 0.15;
    // So many texels of the way are looked at one by one. Of a longer one every second, or third.
    static const float LONGEST = 128.0;
    float2 to_depth = float2((float)rw / (float)src_w, (float)rh / (float)src_h);
    float reach = length((late_pixel(wr + shift * NEAREST) - late_pixel(wr)) * to_depth);
    // Under a quarter of a depth texel even for the nearest surface.
    if (reach < 0.25)
        return late_pixel(wr);

    // The way from far off (0) to the nearest there can be, in texels of the depth, which lies
    // differently if it is another picture's. The steps are the same for the pixels beside this one,
    // or an edge would come out ragged.
    float2 from = late_texel(late_seen(wr, 1e-4)), to = late_texel(late_seen(wr + shift * NEAREST, NEAREST));
    float way = max(reach, length(to - from)), texel_w = NEAREST / way, step_w = texel_w * ceil(way / LONGEST);
    // Where on the way something of that inverse distance is met: the head that looks has turned from
    // the one that the depth counts from, and to the sides that is a tenth soon.
    float ahead = -late_seen(wr, 0.0).z, grows = -late_seen(wr + shift, 1.0).z - ahead;
    float start = min(late_met(late_most(e, to, from, NEAREST), ahead, grows), NEAREST);
    if (start < 0.5 * texel_w)
        return late_pixel(wr + shift * late_met(late_inverse(e, wr + shift * (0.5 * start), 0.5 * start).x, ahead, grows));
    int i = (int)ceil(start / step_w);
    float w = (float)i * step_w;
    float2 s = late_inverse(e, wr + shift * w, w);
    if (s.y <= s.x)
        return late_pixel(wr + shift * min(late_met(s.x, ahead, grows), 2.0 * NEAREST));
    float gap = s.y - s.x;
    float open_w = w;    // the last point seen in front of the scene,
    float open_s = s.x;  // and the scene behind it
    int part = i;        // the tiles have been asked down to here
    int stretch = max((int)(1.7 * (float)TILE * texel_w / step_w), 1);
    [loop]
    for (int n = 0; n < 160 && i > 0; ++n)
    {
        [branch] if (i <= part && gap > 0.0)
        {
            // Where nothing is near enough to be met, the way is passed without a look at the depth.
            int was = i;
            [loop]
            for (int m = 0; m < 16 && i > 0 && i <= part; ++m)
            {
                part = max(i - stretch, 0);
                float mid_w = 0.5 * (float)(i + part) * step_w;
                float most = late_around(e, late_texel(late_seen(wr + shift * mid_w, mid_w)));
                i = clamp((int)ceil(late_met(most, ahead, grows) / step_w), part, i);
            }
            [branch] if (i < was)
            {
                open_w = w = (float)i * step_w;
                s = late_inverse(e, wr + shift * w, w);
                open_s = s.x;
                gap = s.y - s.x;
            }
        }
        --i;
        float next_w = (float)i * step_w;
        float2 next = late_inverse(e, wr + shift * next_w, next_w);
        float next_gap = next.y - next.x;
        [branch] if (gap > 0.0 && next_gap <= 0.0)
        {
            // The scene was reached in between. A slope closes the gap, an edge does not.
            float front = w, back = next_w, front_gap = gap, back_gap = next_gap;
            float mid = back, mid_gap = back_gap;
            [unroll]
            for (int j = 0; j < 2; ++j)
            {
                mid = back + (front - back) * saturate(-back_gap / max(front_gap - back_gap, 1e-6));
                float2 m = late_inverse(e, wr + shift * mid, mid);
                mid_gap = m.y - m.x;
                if (mid_gap > 0.0) { front = mid; front_gap = mid_gap; open_w = mid; open_s = m.x; }
                else { back = mid; back_gap = mid_gap; }
            }
            if (abs(mid_gap) <= 0.75 * texel_w)
                return late_clear(e, wr + shift * mid, mid, texel_w, shift);
        }
        if (next_gap > 0.0) { open_w = next_w; open_s = next.x; }
        w = next_w;
        gap = next_gap;
    }
    // Hidden from the drawn eye behind a nearer edge. The other eye may have seen it.
    float across = e == 0 ? -afw_baseline : afw_baseline;
    float other_w = late_met(open_s, ahead, grows), behind_w = other_w;
    [unroll]
    for (int o = 0; o < 2; ++o)
    {
        float3 dir = wr + (shift + float3(across, 0.0, 0.0)) * other_w;
        float2 seen = late_inverse(1 - e, dir, other_w);
        float2 at = late_pixel(dir);
        if (abs(seen.y - seen.x) <= max(0.04 * seen.x, 0.01)
            && all(at >= 0.0) && all(at < float2((float)src_w, (float)src_h)))
        {
            eye = 1 - e;
            float3 whole = shift + float3(across, 0.0, 0.0);
            return late_clear(eye, dir, other_w, texel_w * length(shift) / max(length(whole), 1e-5), whole);
        }
        // The near thing itself does not belong here.
        other_w = late_met(seen.x, ahead, grows);
        if (other_w >= open_w)
            break;
    }
    // Neither did.
    veil = 1.0;
    return late_behind(e, wr + shift * behind_w, behind_w, lerp(open_s, open_w / max(ahead + grows * open_w, 0.05), 0.5), (flags & F_LATE_BETWEEN) != 0u ? 6.0 : 2.0 * SOFT);
}

// A soft patch for what no eye has seen.
float4 late_veil(int e, float2 q, float r)
{
    static const float2 AROUND[8] = {
        float2(0.0, 1.0), float2(0.0, -1.0), float2(0.0, 0.5), float2(0.0, -0.5),
        float2(0.5, 0.0), float2(-0.5, 0.0), float2(0.35, 0.8), float2(-0.35, -0.8)
    };
    float4 c = frame_at_eye(e, q);
    [unroll]
    for (int i = 0; i < 8; ++i)
        c += frame_at_eye(e, q + AROUND[i] * r);
    return c / 9.0;
}

// ---------------------------------------------------------------------------
// Late Hands. Rooms, all seen from the drawn head in its camera's axes: where the hands are now,
// and where they were drawn, which is what the depth has. An in-between picture is made up from the
// pair before and that one, and shows a hand that moves in both places and halfway, half see-through.
// So there the hands and what they leave behind are taken from the real pair. The numbers are laid
// out in `late_hands.rs`.
// ---------------------------------------------------------------------------
// Rows of one hand. In the 14th's w: whether it moved further than a hair is wide. In the 57th's:
// whether the depth comes with the title's classes.
static const uint HAND_BENDS = 10u; // now (w: the same for what the hand holds), as the depth has it (w: which boxes there are), halfway (w: how many places), before
static const uint HAND_CUBES = 14u; // for each box: now, as the depth has it, halfway, before
static const uint HAND_EDGES = 50u; // for each box: the left eye, the right eye
static const uint HAND_SHIFTS = 56u; // in the second w whether the thing is of glass
static const uint HAND_BONES = 59u; // how far the elbow is from there to where the depth has it: now, halfway, before
uint hand_boxes(uint h) { return (uint)hand_rows[h + HAND_BENDS + 1u].w; }
uint hand_places(uint h) { return (uint)hand_rows[h + HAND_BENDS + 2u].w; }
bool hand_moved(uint h) { return hand_rows[h + HAND_BENDS + 3u].w > 0.5; }
float3 hand_map(uint at, float3 p)
{
    float4 q = float4(p, 1.0);
    return float3(dot(hand_rows[at], q), dot(hand_rows[at + 1u], q), dot(hand_rows[at + 2u], q));
}
// Whether a box can be seen under the tangents `t` (right, down) from an eye, now or in the picture.
bool hand_near(uint h, uint n, int e, float2 t)
{
    float4 around = e == 0 ? hand_rows[h + HAND_EDGES + 2u * n] : hand_rows[h + HAND_EDGES + 2u * n + 1u];
    return all(t > around.xy) && all(t < around.zw);
}
// A place on the forearm, now (0), halfway (1) or before (2), to where the depth has it. The bone stays
// straight, and its skin is moved only; right before the wrist it turns with the hand.
float3 arm_drawn(uint h, uint place, float3 p)
{
    float3 elbow = hand_rows[h + HAND_BONES + place].xyz;
    float3 along = hand_rows[h + HAND_BENDS + (place == 0u ? 0u : 1u + place)].xyz, to = hand_rows[h + HAND_BENDS + 1u].xyz;
    float up = saturate(dot(p + elbow - hand_rows[h + HAND_ELBOW].xyz, along));
    float3 q = p + elbow + up * (to / max(dot(to, to), 1e-4) - along / max(dot(along, along), 1e-4));
    return lerp(q, hand_map(h + 3u * place, p), smoothstep(0.75, 1.0, up));
}
// From where the picture shows a hand to where the depth has it. `place` 0: the same, 1: halfway,
// 2: the pair before.
float3 hand_drawn(uint h, uint place, float3 p, bool arm)
{
    if (place == 0u)
        return p;
    return arm ? arm_drawn(h, place, p) : hand_map(h + 3u * place, p);
}
float3 eye_seat(int e) { return float3((e == 0 ? -0.5 : 0.5) * afw_baseline, 0.0, 0.0); }
// How far along `along`, which then points inwards, a place is outside the picture's edge.
float over_edge(int e, uint edge, inout float3 along, float3 q)
{
    float3 inwards = edge < 3u ? float3(0.0, edge == 1u ? 1.0 : -1.0, -0.99 * th) : float3(edge == 3u ? 1.0 : -1.0, 0.0, -0.99 * tw);
    float toward = dot(inwards, along);
    along = toward < 0.0 ? -along : along;
    return -dot(inwards, q - eye_seat(e)) / max(abs(toward), 1e-4);
}
// From now to the depth.
// Of the forearm or a long weapon that was drawn past the picture's edge there is nothing to show:
// the part before the edge carries on there, mirrored along it.
float3 then_at(int e, uint h, float3 p, bool arm)
{
    float3 q, along;
    uint edges;
    if (arm)
    {
        q = arm_drawn(h, 0u, p);
        along = hand_rows[h + HAND_BENDS + 1u].xyz;
        edges = (uint)hand_rows[h + HAND_ELBOW].w;
    }
    else
    {
        q = hand_map(h, p);
        along = hand_rows[h + HAND_CUBES + 27u].xyz;
        edges = (uint)hand_rows[h + HAND_BENDS].w;
    }
    uint edge = e == 0 ? edges & 7u : edges >> 3;
    if (edge == 0u)
        return q;
    float past_it = over_edge(e, edge, along, q);
    return q + along * clamp(2.0 * past_it, 0.0, 1.2 / max(dot(along, along), 1e-6));
}
// Where the way `d` (1 m ahead) from `o` goes through a box: from x to y metres ahead.
float2 hand_span(uint cube, float3 o, float3 d, float3 room)
{
    float3 at = hand_map(cube, o);
    float3 way = float3(dot(hand_rows[cube].xyz, d), dot(hand_rows[cube + 1u].xyz, d), dot(hand_rows[cube + 2u].xyz, d));
    way = abs(way) < 1e-5 ? 1e-5 : way;
    float3 a = (-room - at) / way, b = (room - at) / way;
    float3 lo = min(a, b), hi = max(a, b);
    return float2(max(max(lo.x, lo.y), max(lo.z, 0.05)), min(min(hi.x, hi.y), hi.z));
}

// A weapon's box is tall and has some of the forearm in it, which bends and does not turn with it.
bool hand_other(uint h, bool arm, float3 was)
{
    if (arm)
        return length(hand_map(h + HAND_CUBES + 3u, was).yz) > 1.0;
    // Nor does the arm of the hand in front.
    [unroll]
    for (uint i = 0u; i < 2u; ++i)
    {
        uint g = i * HAND_ROWS;
        float3 at = hand_map(g + HAND_CUBES + 3u, was);
        // Thicker towards the elbow (-1), and on past it.
        float thick = lerp(1.25, 0.7, saturate(at.x + 0.5));
        if ((hand_boxes(g) & 1u) != 0u && length(at.yz) < thick && at.x > -1.7 && at.x < 0.8 && any(abs(hand_map(g + HAND_CUBES + 15u, was)) > 1.0))
            return true;
    }
    return false;
}

// The hand as it is now along `d` from `o`, looked up in the depth it was drawn with. Gives how far
// ahead it is, or a negative number, and where that was then. `guess`: that place was hidden behind
// another part of the hand, and `was` is beside it.
float hand_hit(int e, uint h, bool arm, float2 span, float3 o, float3 d, out float3 was, out bool guess)
{
    was = 0.0;
    guess = false;
    uint who = h / HAND_ROWS;
    float3 seat = eye_seat(e);
    float3 a = then_at(e, h, o + d * span.x, arm) - seat;
    float3 b = then_at(e, h, o + d * span.y, arm) - seat;
    // The picture has nothing nearer than this, the weapon's stock may reach there.
    const float NEAREST = -0.05;
    if (b.z > NEAREST)
        return -1.0;
    bool close_by = a.z > NEAREST || span.x <= 0.05;
    if (a.z > NEAREST)
    {
        span.x = lerp(span.x, span.y, (a.z - NEAREST) / (a.z - b.z));
        a = then_at(e, h, o + d * span.x, arm) - seat;
        a.z = min(a.z, NEAREST);
    }
    float2 from = late_texel(late_pair(a, 1.0)), to = late_texel(late_pair(b, 1.0));
    // Everything there is further away, but for a bottle's glass.
    bool glass = !arm && hand_rows[h + HAND_SHIFTS + 1u].w > 0.5;
    if (!glass && late_most(e, from, to, 1e9) < 1.0 / -min(a.z, b.z))
        return -1.0;
    int steps = clamp((int)ceil(length(to - from) / 3.0), 1, 12);
    float t = span.x, beside = -1.0;
    float2 s = hand_inverse(e, a, 1.0, false, who);
    float gap = s.y - s.x;
    float behind = s.x;
    if (gap <= 0.0 && close_by)
    {
        was = a + seat;
        return span.x;
    }
    [loop]
    for (int i = 1; i <= steps; ++i)
    {
        // Even in the inverse distance, as the picture is.
        float next = 1.0 / lerp(1.0 / span.x, 1.0 / span.y, (float)i / (float)steps);
        s = hand_inverse(e, then_at(e, h, o + d * next, arm) - seat, 1.0, false, who);
        float next_gap = s.y - s.x, next_behind = s.x;
        if (gap > 0.0 && next_gap <= 0.0)
        {
            float front = t, back = next, front_gap = gap, back_gap = next_gap;
            float mid = back, mid_gap = back_gap;
            [loop]
            for (int j = 0; j < 4 && abs(mid_gap) > 0.004 * s.y; ++j)
            {
                // Halfway every other time: an edge would hold the other way up.
                float share = (j & 1) == 0 ? saturate(-back_gap / max(front_gap - back_gap, 1e-6)) : 0.5;
                mid = lerp(back, front, share);
                s = hand_inverse(e, then_at(e, h, o + d * mid, arm) - seat, 1.0, false, who);
                mid_gap = s.y - s.x;
                if (mid_gap > 0.0) { front = mid; front_gap = mid_gap; behind = s.x; }
                else { back = mid; back_gap = mid_gap; }
            }
            // A surface was reached, or the way goes behind an edge of it by less than a finger.
            if (abs(mid_gap) <= 0.02 * s.y * s.y)
            {
                was = then_at(e, h, o + d * mid, arm);
                return mid;
            }
            // Behind another part of the hand, with the hand beside that too.
            if (beside < 0.0 && front_gap < 0.12 * behind * behind)
                beside = front;
        }
        t = next;
        gap = next_gap;
        behind = next_behind;
    }
    if (beside > 0.0)
    {
        // On the surface there, not in the air before it.
        was = then_at(e, h, o + d * beside, arm) - seat;
        s = hand_inverse(e, was, 1.0, false, who);
        was = seat + was * (s.y / max(s.x, 1e-4));
        if (!hand_other(h, arm, was))
        {
            guess = true;
            return beside;
        }
    }
    if (!arm)
        return -1.0;
    // The forearm was behind the weapon there: as it is further up or down where it can be seen.
    uint cube = h + HAND_CUBES;
    float2 at = float2(dot(hand_rows[cube + 1u], float4(o, 1.0)), dot(hand_rows[cube + 2u], float4(o, 1.0)));
    float2 way = float2(dot(hand_rows[cube + 1u].xyz, d), dot(hand_rows[cube + 2u].xyz, d));
    float middle = clamp(-dot(at, way) / max(dot(way, way), 1e-6), span.x, span.y);
    // Thicker towards the elbow, where it bends and the crook opens.
    float along_it = dot(hand_rows[cube], float4(o + d * middle, 1.0));
    if (length(at + way * middle) > lerp(0.8, 0.55, saturate(2.0 * along_it + 0.6)))
        return -1.0;
    float3 hidden = then_at(e, h, o + d * middle, true), along = hand_rows[h + HAND_BENDS + 1u].xyz;
    s = hand_inverse(e, hidden - seat, 1.0, false, who);
    // Or behind what is not the hand's: the upper arm, which comes from nearer by and stays.
    bool covered = s.x <= 0.0 && pair_at(e, (int2)clamp(late_texel(late_pair(hidden - seat, 1.0)) - hand_jitter(e), 0.0, float2((float)rw, (float)rh) - 1.0)) > s.y;
    if (s.x <= s.y && !covered)
    {
        // Its middle can be seen beside the weapon, only the skin before that was hidden, by less
        // than 6 cm. Where nothing of it is, `s.x` is 0.
        if (s.y - s.x > 0.06 * s.x * s.y || s.x <= 0.0)
            return -1.0;
        was = seat + (hidden - seat) * (s.y / s.x);
        guess = true;
        return middle;
    }
    float up = dot(hidden - hand_rows[h + HAND_ELBOW].xyz, along);
    [loop]
    for (int m = 2; m < 16; ++m)
    {
        float by = ((m & 1) == 0 ? 0.06 : -0.06) * (float)(m / 2);
        if (abs(up + by - 0.5) > 0.5)
            continue;
        float3 there = hidden + along * (by / max(dot(along, along), 1e-6)) - seat;
        s = hand_inverse(e, there, 1.0, false, who);
        if (s.x > s.y && s.x - s.y < 0.075 * s.y * s.y)
        {
            was = seat + there * (s.y / s.x);
            guess = true;
            return middle;
        }
    }
    return -1.0;
}

// Whether what a long weapon shows at `p` was mirrored at an edge that it does not reach.
bool hand_ends(int e, uint h, float3 p)
{
    uint edges = (uint)hand_rows[h + HAND_BENDS].w;
    uint edge = e == 0 ? edges & 7u : edges >> 3;
    if (edge == 0u)
        return false;
    float3 q = hand_map(h, p), along = hand_rows[h + HAND_CUBES + 27u].xyz;
    float past_it = over_edge(e, edge, along, q);
    if (past_it <= 0.0)
        return false;
    float2 s = hand_inverse(e, q + along * past_it - eye_seat(e), 1.0, false, h / HAND_ROWS);
    return s.x < 0.6 * s.y;
}

// So far around a hand an in-between picture has wrong what is behind it (m, at arm's length).
static const float SMEARED = 0.03;
// A box's rows are as long as it is small.
float3 cube_sizes(uint cube) { return float3(length(hand_rows[cube].xyz), length(hand_rows[cube + 1u].xyz), length(hand_rows[cube + 2u].xyz)); }

// Whether the picture of eye `e` shows a hand at `q` that has moved since.
bool hand_was_at(int e, float2 q)
{
    float3 d = eye_ray(q), seat = eye_seat(e);
    float3 apart = float3(k, cap, conv_px);
    bool clear = has_back() && !by_elbow(e, d);
    [loop]
    for (uint i = 0u; i < 2u; ++i)
    {
        uint h = i * HAND_ROWS, boxes = hand_boxes(h), places = hand_places(h);
        bool margin = hand_moved(h);
        float smeared = places > 1u && clear ? SMEARED : 0.0;
        [loop]
        for (uint m = 0u; m < 3u * places; ++m)
        {
            uint n = m % 3u, place = m / 3u;
            if ((boxes >> n & 1u) == 0u || !hand_near(h, n, e, float2(d.x, -d.y)))
                continue;
            float2 span = hand_span(h + HAND_CUBES + 12u * n + 3u + 3u * place, seat, d, 1.0 + smeared * cube_sizes(h + HAND_CUBES + 12u * n + 3u));
            if (span.x >= span.y)
                continue;
            // What the depth has where that was drawn, and whether it is the hand.
            float3 then = hand_drawn(h, place, seat + d * (0.5 * (span.x + span.y)), n == 0u) - seat;
            if (then.z > -0.04)
                continue;
            float2 s = hand_inverse(e, then, 1.0, margin, i);
            // The made up edges are wide.
            if (places > 1u)
            {
                float r = 0.012 * -then.z;
                s.x = max(s.x, max(hand_inverse(e, then + float3(r, 0.0, 0.0), 1.0, margin, i).x, hand_inverse(e, then - float3(r, 0.0, 0.0), 1.0, margin, i).x));
                s.x = max(s.x, max(hand_inverse(e, then + float3(0.0, r, 0.0), 1.0, margin, i).x, hand_inverse(e, then - float3(0.0, r, 0.0), 1.0, margin, i).x));
                // And what is beside a hand was dragged along with it.
                [branch] if (smeared > 0.0 && s.x <= 0.0)
                {
                    r = 0.75 * smeared * -then.z;
                    s.x = max(s.x, max(hand_inverse(e, then + float3(r, r, 0.0), 1.0, margin, i).x, hand_inverse(e, then - float3(r, r, 0.0), 1.0, margin, i).x));
                    s.x = max(s.x, max(hand_inverse(e, then + float3(-r, r, 0.0), 1.0, margin, i).x, hand_inverse(e, then - float3(-r, r, 0.0), 1.0, margin, i).x));
                }
            }
            float3 found = seat + (then + apart) * (s.y / max(s.x, 1e-4)) - apart;
            if (all(abs(hand_map(h + HAND_CUBES + 12u * n + 3u, found)) < 1.03 + smeared * cube_sizes(h + HAND_CUBES + 12u * n + 3u)) && !hand_other(h, n == 0u, found))
            {
                return true;
            }
        }
    }
    return false;
}

// Whether a hand can be seen near the tangents `t`, now or in the picture.
bool hand_region(int e, float2 t)
{
    bool any_near = false;
    [unroll]
    for (uint m = 0u; m < 6u; ++m)
    {
        uint h = m / 3u * HAND_ROWS;
        any_near = any_near || ((hand_boxes(h) >> (m % 3u) & 1u) != 0u && hand_near(h, m % 3u, e, t));
    }
    return any_near;
}

// Whether the real picture of eye `e` shows a hand at `q`.
bool hand_here(int e, float2 q)
{
    float3 d = eye_ray(q);
    float far = 1.0 / max(hand_inverse(e, d, 1e-4, true, EITHER).x, 1e-4);
    if (far > 1.5)
        return false;
    float3 p = eye_seat(e) + d * far;
    [loop]
    for (uint m = 0u; m < 6u; ++m)
    {
        uint h = m / 3u * HAND_ROWS;
        if ((hand_boxes(h) >> (m % 3u) & 1u) != 0u && all(abs(hand_map(h + HAND_CUBES + 12u * (m % 3u) + 3u, p)) < 1.03))
            return true;
    }
    return false;
}

// A remembered background, that of the pair or the `past` one, where it would show what lies along `way`
// at the inverse distance `w` (at `way + by * w`): the inverse distance of what it has there, measured
// along `way` as well, or -1 if it does not know.
float back_look(int e, bool past, float3 way, float3 by, float w, out float2 at)
{
    float2 size = float2((float)src_w, (float)src_h), edges = past ? back_has.zw : float2(tw, th);
    float3 p = way + by * w;
    at = (float2(p.x, -p.y) / (max(-p.z, 1e-3) * edges) * 0.5 + 0.5) * size;
    if (p.z > -1e-3 || any(at < 0.0) || any(at >= size))
        return -1.0;
    int3 texel = int3((int2)at + int2(e * (int)src_w, 0), 0);
    float seen;
    [branch] if (past) seen = past_inv.Load(texel); else seen = back_inv.Load(texel);
    return seen > 0.0 ? -way.z / max(1.0 / seen + by.z, 0.02) : -1.0;
}
// Where it has what is seen along `way`: from near to far, the first surface met. Gives its inverse
// distance, or 0 if it does not know.
float back_find(int e, bool past, float3 way, float3 by, out float2 at)
{
    static const float NEAREST = 2.5;
    float2 size = float2((float)src_w, (float)src_h), edges = past ? back_has.zw : float2(tw, th);
    float3 p = way + by * NEAREST;
    float went = length((p.xy / max(-p.z, 0.05) - way.xy / max(-way.z, 0.05)) / edges * 0.5 * size);
    int steps = went < 0.5 ? 0 : clamp((int)ceil(went / 4.0), 1, 12);
    float furthest = 1e9;
    float2 beside = 0.0, to;
    bool before_it = true;
    [loop]
    for (int i = 0; i <= steps; ++i)
    {
        float w = steps == 0 ? 0.0 : NEAREST * (1.0 - (float)i / (float)steps);
        float seen = back_look(e, past, way, by, w, to);
        if (seen < 0.0)
            continue;
        if (seen < furthest) { furthest = seen; beside = to; }
        if (seen >= w && before_it)
        {
            [loop]
            for (int j = 0; j < 4; ++j)
            {
                float there = back_look(e, past, way, by, seen, to);
                if (there < 0.0)
                    break;
                if (abs(there - seen) * went < 0.75 * NEAREST) { at = to; return there; }
                seen = there;
            }
        }
        before_it = seen < w;
    }
    // Hidden behind something nearer there too: what is beside that goes on.
    at = beside;
    return furthest < 1e8 ? furthest : 0.0;
}
float4 back_color(int e, bool past, float2 at)
{
    float2 size = float2((float)src_w, (float)src_h);
    float2 p = clamp(at, 0.5, size - 0.51) + float2((float)e * size.x, 0.0), uv = p / float2(2.0 * size.x, size.y);
    float4 d;
    [branch] if (past) d = past_inv.Gather(lin_clamp, uv); else d = back_inv.Gather(lin_clamp, uv);
    [branch] if (all(d > 0.0))
        return past ? past_tex.SampleLevel(lin_clamp, uv, 0.0) : back_tex.SampleLevel(lin_clamp, uv, 0.0);
    // Beside what is not known: the nearest texel that is.
    float2 f = frac(p - 0.5);
    float4 much = (d > 0.0 ? 1.0 : 0.0) * float4((1.0 - f.x) * f.y, f.x * f.y, f.x * (1.0 - f.y), (1.0 - f.x) * (1.0 - f.y));
    float most = max(max(much.x, much.y), max(much.z, much.w));
    int2 to = (int2)floor(p - 0.5) + (most == much.x ? int2(0, 1) : most == much.y ? int2(1, 1) : most == much.z ? int2(1, 0) : int2(0, 0));
    return past ? past_tex.Load(int3(to, 0)) : back_tex.Load(int3(to, 0));
}
// Nearer than this things go along with the seat in a vehicle (inverse distance).
static const float ALONG = 0.4;

// As far around an elbow its skin is the forearm's (`late_hands::ELBOW`).
static const float CROOK = 0.08;
// How far the way `d` (1 m ahead) goes past the nearer elbow.
float past_elbow(int e, float3 d)
{
    float least = 1e3;
    [unroll]
    for (uint i = 0u; i < 2u; ++i)
    {
        // The elbows are the first limbs of each hand, in the pair's axes.
        uint first = i == 0u ? 0u : 2u * (uint)skin.w;
        float3 elbow = skin_limbs[first].xyz - eye_seat(e);
        if (skin.x > 0.5 && skin_wrists[i].w > 0.5)
            least = min(least, length(elbow - d * max(dot(elbow, d) / dot(d, d), 0.05)));
    }
    return least;
}
// Whether the pair shows somebody at a texel near an elbow, close by: the player's upper arm.
bool upper_arm(int e, float2 at, float3 d)
{
    bool by = false;
    [branch] if (past_elbow(e, d) < 0.20)
    {
        [loop]
        for (int m = 0; m < 5; ++m)
        {
            int2 p = clamp((int2)floor(at) + int2(m == 1 ? 2 : m == 2 ? -2 : 0, m == 3 ? 2 : m == 4 ? -2 : 0), 0, int2((int)rw, (int)rh) - 1);
            uint kind = kind_at(e, p);
            by = by || ((kind == 1u || kind == 5u) && pair_at(e, p) > 1.5);
        }
    }
    return by;
}

// Whether the pair shows a hand at this texel, or its soft edge or one of its hairs.
bool by_hand(int e, int2 at)
{
    static const int2 CLOSE[13] = {
        int2(0, 0), int2(2, 0), int2(-2, 0), int2(0, 2), int2(0, -2), int2(2, 1), int2(-2, 1), int2(2, -1), int2(-2, -1),
        int2(1, 2), int2(-1, 2), int2(1, -2), int2(-1, -2)
    };
    bool by = false;
    [loop]
    for (int i = 0; i < 13 && !by; ++i)
    {
        int2 p = clamp(at + CLOSE[i], 0, int2((int)rw, (int)rh) - 1);
        float2 s = person_tex.Load(int3(p.x + e * (int)rw, p.y, 0));
        by = s.x > 0.0 || (s.y > 0.0 && kind_at(e, p) == 5u);
    }
    return by;
}
// Whether what was seen around `q`, a place beside or behind a hand, is still there: in the pair before it was
// around `from`. 0 if it is, 1 if it has changed. `now`: what is next to the hand there now, and `now_w` how far
// (inverse distance). If nobody ever saw that place (`known`), that is all there is: 1 close to the hand's edge.
// `light`: how many times brighter it got there, and in `w` whether that is all that changed: a shadow or the sun
// went on, and what was seen only needs the new light.
float back_stale(int e, int2 at, float2 q, bool known, float2 from, out float4 now, out float now_w, out float4 light)
{
    static const int2 AROUND[8] = { int2(4, 0), int2(-4, 0), int2(0, 4), int2(0, -4), int2(3, 3), int2(-3, 3), int2(3, -3), int2(-3, -3) };
    // Texels / 4. Far off much else may have changed: only all of it counts, as when the eyes go under water.
    static const float FAR[7] = { 1.0, 1.5, 2.25, 4.0, 8.0, 14.0, 24.0 };
    float2 pixel = float2((float)src_w, (float)src_h) / float2((float)rw, (float)rh);
    float off = 0.0, all_of = 0.0, least = 1.0, uneven = 0.0;
    int i = 0, most = known ? 56 : 24;
    now = 0.0;
    now_w = 0.0;
    light = 0.0;
    // One or two places say little.
    [loop]
    for (i = 0; i < most && (all_of < 3.0 || (i & 7) != 0); ++i)
    {
        int2 by = (int2)round(float2(AROUND[i & 7]) * FAR[(uint)i >> 3]), p = at + by;
        if (any(p < 0) || any(p >= int2((int)rw, (int)rh)) || any(person_tex.Load(int3(p.x + e * (int)rw, p.y, 0)) != 0.0))
            continue;
        // Nor the player's upper arm or body close by. What nobody saw is the arm there, at its elbow.
        uint kind = kind_at(e, p);
        if ((kind == 1u || kind == 5u) && pair_at(e, p) > 1.5)
        {
            if (!known) return 0.0;
            continue;
        }
        float2 to = float2(by) * pixel, old = from + to;
        // A hand was there as well, and nobody knows what is behind it.
        if (known && (any(old < 0.0) || any(old >= float2((float)src_w, (float)src_h)) || past_inv.Load(int3((int2)old + int2(e * (int)src_w, 0), 0)) <= 0.0))
            continue;
        int3 here = int3(clamp((int2)(q + to), 0, int2((int)src_w, (int)src_h) - 1), 0);
        float4 is = e == 0 ? real_l.Load(here) : real_r.Load(here);
        [branch] if (known)
        {
            float4 was = back_color(e, true, old);
            float3 apart = abs(is.rgb - was.rgb), high = max(is.rgb, was.rgb);
            float much = max(max(apart.x, apart.y), apart.z) / (max(max(high.x, high.y), high.z) + 0.1);
            off += much;
            float3 more = (is.rgb + 0.02) / (was.rgb + 0.02);
            float mean = dot(more, 1.0 / 3.0);
            light.rgb += more;
            uneven += mean * mean;
            least = min(least, much);
        }
        now += is;
        now_w += pair_at(e, p);
        all_of += 1.0;
    }
    if (all_of == 0.0)
        return 0.0;
    now /= all_of;
    light.rgb /= all_of;
    float mean = dot(light.rgb, 1.0 / 3.0);
    float spread = sqrt(max(uneven / all_of - mean * mean, 0.0)) / max(mean, 0.01);
    light.w = known && mean < 5.0 ? saturate(0.5 * all_of - 1.0) * (1.0 - smoothstep(0.1, 0.25, spread)) : 0.0;
    now_w = max(now_w / all_of, 1e-4);
    return !known ? 1.0 : i <= 24 ? smoothstep(0.08, 0.25, off / all_of) : smoothstep(0.15, 0.35, least);
}

// The pair without its hands: what it shows beside them, and behind them what was seen there before.
[numthreads(8, 8, 1)]
void CS_Backdrop(uint3 tid : SV_DispatchThreadID)
{
    if (tid.x >= 2u * src_w || tid.y >= src_h)
        return;
    int e = tid.x >= src_w ? 1 : 0;
    float2 q = float2((float)tid.x - (float)(e * (int)src_w), (float)tid.y) + 0.5;
    float3 d = eye_ray(q);
    in_pair = true;
    from_real = true;
    int2 n = (int2)tiles(), tile = clamp((int2)floor(late_texel(d) / (float)TILE), 0, n - 1);
    int2 texel = (int2)floor(late_texel(d) - hand_jitter(e));
    float4 c = 0.0;
    float w = 0.0;
    bool hidden = false, arm = false;
    [branch] if (dmap_srv.Load(int3(tile.x + e * n.x, tile.y + n.y, 0)) >= 0.65)
    {
        arm = upper_arm(e, late_texel(d) - hand_jitter(e), d);
        hidden = arm || hand_inverse(e, d, 1e-4, true, EITHER).x > 0.0;
    }
    float4 real = e == 0 ? real_l.Load(int3((int2)q, 0)) : real_r.Load(int3((int2)q, 0));
    float there = max(late_inverse(e, d, 1e-4).x, 1e-4);
    [branch] if (!hidden)
    {
        c = real;
        w = there;
    }
    // In the crook of an arm is the arm, not what is behind it: nothing is known there.
    else if (past_elbow(e, d) > CROOK)
    {
        float2 at = 0.0;
        uint r = 3u * (uint)e;
        bool older = ((uint)back_has.x & 2u) != 0u;
        [branch] if (older && back_rides())
        {
            w = back_find(e, true, float3(dot(back_ride[r].xyz, d), dot(back_ride[r + 1u].xyz, d), dot(back_ride[r + 2u].xyz, d)),
                float3(back_ride[r].w, back_ride[r + 1u].w, back_ride[r + 2u].w), at);
            w = w > ALONG ? w : 0.0;
        }
        [branch] if (older && w <= 0.0)
            w = back_find(e, true, float3(dot(back_past[r].xyz, d), dot(back_past[r + 1u].xyz, d), dot(back_past[r + 2u].xyz, d)),
                float3(back_past[r].w, back_past[r + 1u].w, back_past[r + 2u].w), at);
        bool known = w > 0.0;
        [branch] if (known)
            c = back_color(e, true, at);
        float4 now, light;
        float now_w;
        float stale = back_stale(e, texel, q, known, at, now, now_w, light);
        [branch] if (stale > 0.0)
        {
            bool clear = !arm && !by_hand(e, texel);
            c = lerp(c, clear ? real : lerp(now, float4(c.rgb * light.rgb, 1.0), light.w), stale);
            w = clear && stale > 0.5 ? there : known ? w : now_w;
        }
    }
    back_uav[tid.xy] = float4(c.rgb, 1.0);
    back_inv_uav[tid.xy] = w;
}

// The background along `d` from the eye `e` as it is now, `s` from where it was drawn.
bool back_seen(int e, float3 d, float3 s, out float4 c)
{
    c = 0.0;
    float2 at = 0.0;
    float w = 0.0;
    uint r = 3u * (uint)e;
    float4 turn = float4(asw_qr_x, asw_qr_y, asw_qr_z, asw_qr_w);
    [branch] if (back_rides())
    {
        w = back_find(e, false, q_rotate(turn, d), q_rotate(turn, s + float3(k, cap, conv_px)), at);
        w = w > ALONG ? w : 0.0;
    }
    [branch] if (w <= 0.0)
        w = back_find(e, false, float3(dot(back_pair[r].xyz, d), dot(back_pair[r + 1u].xyz, d), dot(back_pair[r + 2u].xyz, d)),
            float3(dot(back_pair[r], float4(s, 1.0)), dot(back_pair[r + 1u], float4(s, 1.0)), dot(back_pair[r + 2u], float4(s, 1.0))), at);
    [branch] if (w > 0.0)
        c = back_color(e, false, at);
    return w > 0.0;
}

// Where the real picture has what the drawn one shows at `q`.
float2 pair_pixel(int e, float2 q)
{
    float w = late_inverse(e, eye_ray(q), 1e-4).x;
    return clamp(late_pixel(late_pair(eye_ray(q), w)), 0.0, float2((float)src_w, (float)src_h) - 1.0);
}

// What was behind a hand that has left: what the real picture has there, what the other eye saw, or
// else what is around it.
float4 hand_left(int e, float2 q)
{
    static const float2 AROUND[8] = {
        float2(1.0, 0.0), float2(-1.0, 0.0), float2(0.0, 1.0), float2(0.0, -1.0),
        float2(0.7, 0.7), float2(-0.7, 0.7), float2(0.7, -0.7), float2(-0.7, -0.7)
    };
    static const float FAR[7] = { 0.006, 0.013, 0.024, 0.040, 0.062, 0.095, 0.14 };
    float2 size = float2((float)src_w, (float)src_h);
    q = pair_pixel(e, q);
    in_pair = true;
    from_real = true;
    if (!hand_here(e, q))
        return frame_at_eye(e, q);
    float4 sum = 0.0;
    float all_of = 0.0;
    float away = 0.0; // inverse distance
    [loop]
    for (int i = 0; i < 8; ++i)
    {
        [loop]
        for (int j = 0; j < 7; ++j)
        {
            float2 p = q + AROUND[i] * FAR[j] * size.y;
            if (any(p < 0.0) || any(p >= size))
                break;
            if (hand_here(e, p))
                continue;
            float inner = j > 0 ? FAR[max(j - 1, 0)] : 0.0, outer = FAR[j];
            [loop]
            for (int n = j < 2 ? 2 : 0; n < 3; ++n)
            {
                float mid = 0.5 * (inner + outer);
                if (hand_here(e, q + AROUND[i] * mid * size.y)) inner = mid;
                else outer = mid;
            }
            // The nearest counts most, and what is almost too far hardly.
            float w = 1.0 / (outer * outer) - 1.0 / (0.142 * 0.142);
            w *= w;
            // Clear of the soft edge around it.
            float2 clear = min(q + AROUND[i] * (outer + 0.006) * size.y, size - 1.0);
            sum += w * frame_at_eye(e, clear);
            away += w * late_inverse(e, eye_ray(clear), 1e-4).x;
            all_of += w;
            break;
        }
    }
    if (all_of <= 0.0)
        return frame_at_eye(e, q);
    away /= all_of;
    float3 dir = eye_ray(q), across = float3(e == 0 ? -afw_baseline : afw_baseline, 0.0, 0.0);
    [loop]
    for (int o = 0; o < 4; ++o)
    {
        float3 there = dir + across * away;
        float2 at = late_pixel(there), seen = late_inverse(1 - e, there, away);
        if (any(at < 0.0) || any(at >= size))
            break;
        if (abs(seen.y - seen.x) <= max(0.04 * seen.x, 0.01))
        {
            if (hand_here(1 - e, at))
                break;
            return frame_at_eye(1 - e, at);
        }
        away = seen.x;
    }
    return sum / all_of;
}

// The hand covers this much of the pixel, and the rest shows what is at `under_q` in the picture of
// `under_eye`: `under_gone` as in `hand_left`.
static float hand_cover = 1.0;
static float4 hand_own = 0.0;
static float2 under_q = 0.0;
static int under_eye = 0;
static bool under_gone = false;

// Puts the hands where they are now: `q` becomes the place in the real picture that has the hand
// seen along `wr`, or stays. True where a hand was drawn that has gone.
bool late_hand(int e, float3 wr, inout float2 q, inout int eye, inout float veil, inout bool past_edge)
{
    float2 t = float2(wr.x, -wr.y) / max(-wr.z, 1e-4);
    bool sure = false;
    float best = 1e9, best_w = 1.0;
    float2 best_q = q;
    float3 d = wr / max(-wr.z, 1e-4);
    float3 o = eye_seat(e) + (e == 0 ? float3(asw_lx, asw_ly, asw_lz) : float3(asw_rx, asw_ry, asw_rz));
    // Where the ray goes through the left forearm, the left hand with what it holds, and the right
    // ones. Written out: rows that are not known beforehand are slow to read.
    float4 nearest = 1e9, furthest = 0.0;
    [unroll]
    for (uint m = 0u; m < 6u; ++m)
    {
        uint h = m / 3u * HAND_ROWS, b = m % 3u, part = m / 3u * 2u + min(b, 1u);
        [branch] if ((hand_boxes(h) >> b & 1u) != 0u && hand_near(h, b, e, t))
        {
            float2 one = hand_span(h + HAND_CUBES + 12u * b, o, d, 1.0);
            if (one.x < one.y)
            {
                nearest[part] = min(nearest[part], one.x);
                furthest[part] = max(furthest[part], one.y);
            }
        }
    }
    [loop]
    for (uint i = 0u; i < 2u; ++i)
    {
        uint h = i * HAND_ROWS;
        [loop]
        for (uint n = 0u; n < 2u; ++n)
        {
            float2 span = float2(nearest[2u * i + n], furthest[2u * i + n]);
            if (span.x >= span.y)
                continue;
            float3 was;
            bool guess;
            float ahead = hand_hit(e, h, n == 0u, span, o, d, was, guess);
            if (ahead < 0.0 || (guess ? sure || ahead >= best : sure && ahead >= best) || hand_other(h, n == 0u, was)
                || (n == 1u && hand_ends(e, h, o + d * ahead)))
                continue;
            float3 then = late_pair(was - eye_seat(e), 1.0);
            float2 at = late_pixel(then);
            if (any(at < 0.0) || any(at >= float2((float)src_w, (float)src_h)))
                continue;
            best = ahead;
            best_q = at;
            best_w = 1.0 / max(-then.z, 1e-4);
            sure = !guess;
        }
    }
    float2 inside = clamp(q, 0.0, float2((float)src_w, (float)src_h) - 1.0);
    float scene = 1.0 / max(late_inverse(eye, eye_ray(inside), 1e-4).x, 1e-4);
    // Behind something nearer, a wall or the wheel, it stays hidden.
    bool shown = best < 1e8, before_all = shown && (past_edge || best < scene + 0.03);
    float share = 1.0;
    // Where it has hardly moved, the picture's own edge is right.
    float went = saturate(length(best_q - inside) / 3.0);
    [branch] if (shown && sure && went > 0.0)
    {
        bool had = from_real;
        from_real = true;
        share = lerp(1.0, hand_share(e, best_q, best_w, frame_at_eye(e, best_q), hand_own), went);
        from_real = had;
        if (share < 0.004)
            shown = before_all = false;
    }
    bool gone = (!before_all || share < 1.0) && hand_was_at(eye, inside);
    if (before_all || (shown && gone))
    {
        q = best_q;
        hand_cover = share;
        under_q = inside;
        under_eye = eye;
        under_gone = gone;
        from_real = true;
        eye = e;
        veil = 0.0;
        past_edge = false;
        return false;
    }
    return gone;
}

// Past the drawn picture's edge, where a black bar would show while the head turns: carry the edge
// on, blurred and dimmed the further it is stretched. No turn uncovers half a picture: that far out
// it is black. Cutscenes and scopes are windows in the view and keep their soft border instead.
float4 late_edge(int e, float2 q, float rim)
{
    float2 size = float2((float)src_w, (float)src_h);
    float2 inside = clamp(q, rim + 2.0, size - rim - 3.0);
    float over = length(q - inside);
    float r = clamp(over * 0.35, 1.0, size.y * 0.03);
    static const float2 AROUND[8] = {
        float2(1.0, 0.0), float2(-1.0, 0.0), float2(0.0, 1.0), float2(0.0, -1.0),
        float2(0.7, 0.7), float2(-0.7, 0.7), float2(0.7, -0.7), float2(-0.7, -0.7)
    };
    float4 c = frame_at_eye(e, inside);
    [unroll]
    for (int i = 0; i < 8; ++i)
        c += frame_at_eye(e, clamp(inside + AROUND[i] * r, 0.0, size - 1.0));
    float dim = lerp(1.0, 0.6, saturate(over / (size.y * 0.25))) * (1.0 - smoothstep(0.25, 0.5, over / size.y));
    return float4(c.rgb / 9.0 * dim, 1.0);
}

// Gamepad LT on foot. Only the unused hand payload carries aim data.
// Two extra words after the depth splat buffer store one shared, filtered
// inverse distance and the camera timestamp. No readback on the frame path.
bool use_aim_hud()
{
    return (hand_l1 & 0xFFFFFFF6u) == 0x41494D06u &&
        (flags & (F_HAS_UI | F_FOLLOW)) != 0u &&
        (flags & (F_AER|F_RETICLE|F_HIDE_UI_CENTER|F_HANDS|F_FLAT)) == F_AER;
}

float depth_median(int2 p)
{
    int2 hi = int2(rw,rh)-1;
    float a=dep.Load(int3(clamp(p+int2(-1,0),0,hi),0));
    float b=dep.Load(int3(clamp(p+int2( 1,0),0,hi),0));
    float c=dep.Load(int3(clamp(p+int2(0,-1),0,hi),0));
    float d=dep.Load(int3(clamp(p+int2(0, 1),0,hi),0));
    float v=dep.Load(int3(p,0));
    float lo=max(min(a,b),min(c,d)), high=min(max(a,b),max(c,d));
    return afw_z(clamp(v,min(lo,high),max(lo,high)));
}

float2 aim_intercept(float2 axis)
{
    float3 o=asfloat(uint3(hand_r0,hand_r1,hand_r2));
    return o.xy - axis*o.z;
}

// The way from `p` to an open hand about as high as wide, its fingers up: below nothing inside it.
float hand_line(float2 p, float2 a, float2 b, float r)
{
    float2 ab = b - a;
    return length(p - a - ab * saturate(dot(p - a, ab) / dot(ab, ab))) - r;
}
float hand_shape(float2 p)
{
    float2 q = abs(p - float2(-0.04, -0.42)) - float2(0.26, 0.26);
    float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - 0.16;
    d = min(d, hand_line(p, float2(-0.36, -0.20), float2(-0.50, 0.42), 0.095));
    d = min(d, hand_line(p, float2(-0.15, -0.10), float2(-0.19, 0.74), 0.105));
    d = min(d, hand_line(p, float2(0.07, -0.10), float2(0.11, 0.78), 0.105));
    d = min(d, hand_line(p, float2(0.27, -0.15), float2(0.38, 0.60), 0.105));
    return min(d, hand_line(p, float2(0.24, -0.55), float2(0.70, 0.02), 0.115));
}

[numthreads(1,1,1)]
void CS_Aim(uint3 tid:SV_DispatchThreadID)
{
    uint slot = 0u;
    if (use_aim_hud())
    {
        float2 axis=float2(reticle_tx,reticle_ty);
        float sourceX = ((hand_l1 & 1u)==0u ? -0.5 : 0.5)*abs(afw_baseline);
        float2 offset=aim_intercept(axis)-float2(sourceX,0);
        float inv=0.0;
        bool ok=all(abs(axis)<float2(tw,th)) && all(isfinite(offset));
        // Project the unmodified game camera ray into this real eye's depth.
        [unroll] for (int j=0;j<3;j++)
        {
            float2 t=axis+offset*inv;
            float2 uv=0.5+t/float2(2*tw,-2*th);
            float z=depth_median(texel_at(uv*float2(src_w,src_h)));
            float nextInv=1.0/max(z,1.0);
            ok = ok && all(uv>0) && all(uv<1) && isfinite(z) && z>=1.0 &&
                (j!=2 || length(offset*(nextInv-inv)) < 0.002);
            inv=nextInv;
        }
        // Never use a weapon/hand just in front of the camera as the HUD plane.
        // If depth jumps at an edge, ease back to the original HUD instead.
        bool reset=(hand_l1 & 8u)!=0u;
        float prev=reset ? -1.0 : asfloat(land[slot]);
        uint dt=reset ? 0u : hand_l0-land[slot+1];
        if (ok || (prev>=0 && dt<=160u))
        {
            float target=ok ? inv : 0.0;
            if(prev>=0 && dt<=160u)
            {
                // Generated/repeated frames from the same camera do not advance the filter.
                float alpha=1.0-exp2(-float(dt)/45.0);
                inv=lerp(prev,target,alpha);
            }
            else inv=target;
        }
        else inv=-1.0;
        land[slot]=asuint(inv);
        land[slot+1]=hand_l0;
    }

    // Center-crosshair optical autofocus for zoomed binoculars & weapon scopes (`asw_stale` bits 8..16).
    if (((asw_stale >> 8) & 0xFFu) != 0u)
    {
        int2 c0 = int2((int)(rw / 2u), (int)(rh / 2u));
        int dx = max((int)(rw / 120u), 2);
        int dy = max((int)(rh / 120u), 2);
        float z0 = depth_median(c0);
        float z1 = depth_median(c0 + int2(-dx, 0));
        float z2 = depth_median(c0 + int2( dx, 0));
        float z3 = depth_median(c0 + int2(0, -dy));
        float z4 = depth_median(c0 + int2(0,  dy));
        // 5-tap median rejects thin foreground wires/grass blades crossing the exact center pixel.
        float lo = max(min(z1, z2), min(z3, z4));
        float hi = min(max(z1, z2), max(z3, z4));
        float z_med = clamp(z0, min(lo, hi), max(lo, hi));
        float target_inv = isfinite(z_med) ? (1.0 / clamp(z_med, 1.2, 400.0)) : (1.0 / 400.0);
        bool reset_dof = (asw_stale & (1u << 16)) != 0u;
        float prev_inv = reset_dof ? -1.0 : asfloat(land[slot + 2u]);
        float next_inv = (isfinite(prev_inv) && prev_inv > 0.0) ? lerp(prev_inv, target_inv, 0.14) : target_inv;
        land[slot + 2u] = asuint(next_inv);
    }
}



[numthreads(8, 8, 1)]
void CS_Warp(uint3 tid : SV_DispatchThreadID)
{
    if (tid.x >= 2u * eye_w || tid.y >= eye_h)
        return;

    int e = tid.x < eye_w ? 0 : 1;
    uint ox = tid.x - (uint)e * eye_w;
    uint2 op = uint2(ox, tid.y);

    float left_t  = (e == 0) ? out_l : in_r;
    float right_t = (e == 0) ? in_l  : out_r;
    float top_t   = (e == 0) ? top_l : top_r;
    float bot_t   = (e == 0) ? bot_l : bot_r;

    float2 wu = float2(((float)ox + 0.5) / (float)eye_w, ((float)tid.y + 0.5) / (float)eye_h);
    float3 ray = float3(-left_t + wu.x * (left_t + right_t), top_t - wu.y * (top_t + bot_t), -1.0);
    float3 wr = float3(
        dot(float3(rot0, rot1, rot2), ray),
        dot(float3(rot3, rot4, rot5), ray),
        dot(float3(rot6, rot7, rot8), ray)
    );
    // Keep the unwarped ray (before per-eye AER `asw_qr` and `F_PREDICT`) for the shared
    // `ui_tex` plane so HUD and button prompts never split/double across eyes on head turns.
    float3 wr_ui = wr;
    if ((flags & (F_AER | F_AFW)) == F_AER && e == (int)(asw_stale & 3u) && asw_qr_w < 0.999999)
    {
        wr = q_rotate(float4(asw_qr_x, asw_qr_y, asw_qr_z, asw_qr_w), wr);
    }
    // The HUD keeps the head's axes (`wr_ui`), only the picture was drawn looking further down.
    if ((flags & (F_VIEW_TILT | F_AFW)) == F_VIEW_TILT)
    {
        float st, ct;
        sincos(aim_shift, st, ct);
        wr = float3(wr.x, ct * wr.y - st * wr.z, st * wr.y + ct * wr.z);
    }

    if (wr.z > -1e-4)
    {
        write_eye(e, op, float4(0.0, 0.0, 0.0, 1.0));
        return;
    }

    if ((flags & F_PREDICT) != 0u)
    {
        // Only game-camera rotation. Runtime timewarp still owns head movement.
        float3 delta = float3(asw_rx,asw_ry,0);
        wr += float3(-wr.z * delta.xy, dot(wr.xy,delta.xy));
    }
    float2 t = float2(wr.x, -wr.y) / max(-wr.z, 1e-6);
    // Native Parallel Off-Axis Asymmetric AER: `grcViewport` rendered each eye with 0-deg cant
    // (`z_L == z_R` everywhere so shadow cascades & clustered lights match) and off-axis shear
    // centered on the eye's OpenXR asymmetric tangent box. Shift `t` into the rendered center.
    if ((flags & (F_AER | F_ASYM_CANT)) == (F_AER | F_ASYM_CANT))
    {
        t.x -= 0.5 * (right_t - left_t);
        t.y -= 0.5 * (bot_t - top_t);
    }
#ifdef FOR_CS_WarpLate
    // Overlaps a little, where both come to the same.
    if ((flags & F_LATE_HANDS) != 0u && hand_region(e, t * 1.002) && hand_region(e, t * 0.998))
        return;
#endif
#ifdef FOR_CS_WarpHands
    if (!hand_region(e, t))
        return;
#endif
    float eff_tw = (clamp_tw > 0.01) ? min(tw, clamp_tw) : tw;
    float eff_th = (clamp_th > 0.01) ? min(th, clamp_th) : th;
    bool late = (flags & F_LATE) != 0u;
#ifdef LATE_ONLY
    bool whole = false;
#else
    bool whole = !late && edge_fade < 0.0;
#endif
    bool carries = whole && (abs(t.x) >= eff_tw || abs(t.y) >= eff_th);
    bool fill = (flags & F_LATE_FILL) != 0u || carries;
    if (!fill && (abs(t.x) >= eff_tw || abs(t.y) >= eff_th))
    {
        // Fill any rolled corner pixels with the same soft ambient color so opaque Layer 1
        // transitions seamlessly into the 16-deg Layer 0 background with zero black slivers.
        if ((flags & F_AMBIENT_FILL) != 0u)
        {
            float2 ct = clamp(t, float2(-eff_tw, -eff_th), float2(eff_tw, eff_th));
            float2 uv = clamp(float2(0.5 + ct.x / (2.0 * tw), 0.5 + ct.y / (2.0 * th)), 0.04, 0.96);
            float2 over = max(abs(t) - float2(eff_tw, eff_th), 0.0);
            float over_ang = length(over / (1.0 + ct * ct));
            // 3x slower angular falloff and higher floor so ambient fill reaches far into the periphery.
            float atten = max(exp(-over_ang * 0.14) * 0.88, 0.45);
            int se = ((flags & F_AER) != 0u) ? e : 0;
            float2 dims = float2((float)src_w, (float)src_h);
            float2 px_uv = uv * dims;
            float r1 = max(24.0, dims.y * 0.022);
            float r2 = r1 * 2.0; // ~144-156 px at 3552p (3x previous 48 px blur radius)
            float2 hi = max(dims - 1.0, 0.0);
            float3 amb = (
                frame_at_eye(se, px_uv).rgb +
                frame_at_eye(se, clamp(px_uv + float2(-r1, 0.0), 0.0, hi)).rgb +
                frame_at_eye(se, clamp(px_uv + float2( r1, 0.0), 0.0, hi)).rgb +
                frame_at_eye(se, clamp(px_uv + float2(0.0, -r1), 0.0, hi)).rgb +
                frame_at_eye(se, clamp(px_uv + float2(0.0,  r1), 0.0, hi)).rgb +
                frame_at_eye(se, clamp(px_uv + float2(-r2, -r2), 0.0, hi)).rgb +
                frame_at_eye(se, clamp(px_uv + float2( r2, -r2), 0.0, hi)).rgb +
                frame_at_eye(se, clamp(px_uv + float2(-r2,  r2), 0.0, hi)).rgb +
                frame_at_eye(se, clamp(px_uv + float2( r2,  r2), 0.0, hi)).rgb
            ) * (1.0 / 9.0);
            if ((flags & F_HDR) != 0u)
                amb = hdr_to_sdr(amb);
            if (gamma_lift > 1.001)
                amb = pow(max(amb, 0.0), 1.0 / gamma_lift);
            amb = saturate(amb * atten) * (1.0 - title_fade());
            if ((flags & F_OUT_LINEAR) != 0u)
            {
                amb = lerp(amb / 12.92, pow((amb + 0.055) / 1.055, 2.4), step(0.04045, amb));
            }
            write_eye(e, op, float4(amb, 1.0));
            return;
        }
        write_eye(e, op, float4(0.0, 0.0, 0.0, 1.0));
        return;
    }

    float edge = 1.0;
    if (!fill && edge_fade > 0.0 && (flags & F_AMBIENT_FILL) == 0u)
    {
        // Fast exact-derivative angular edge fade on floating screens; immersive mode
        // transitions directly into the ambient peripheral fill without a black seam.
        float fade_tx = edge_fade * (1.0 + eff_tw * eff_tw);
        float fade_ty = edge_fade * (1.0 + eff_th * eff_th);
        edge = smoothstep(0.0, fade_tx, eff_tw - abs(t.x)) *
               smoothstep(0.0, fade_ty, eff_th - abs(t.y));
    }

    float e2s = (float)src_w / (float)eye_w;
    float s2e = (float)eye_w / (float)src_w;
    float sy2e = (float)eye_h / (float)src_h;
    float fe = -eye_fac(e);

    float2 f = (t / float2(tw, th) + 1.0) * 0.5 * float2((float)src_w, (float)src_h);
    float ex = f.x * s2e;
    float y = f.y;

    float2 q0 = float2(ex * e2s, y);
    float2 dv = baseline_vec() * e2s;

    float mm = ex;
    float shown = 0.0;
    float hole = 0.0;
    float hole_cut = 0.0;
    float hole_far_d = 0.0;
    float hole_d = 0.0;

    if ((flags & (F_FLAT | F_AER)) == 0u && k > 0.0 && !carries)
    {
        // Only read the 96 MB `land` occlusion buffer in Depth 3D mode (saves 96 MB/frame VRAM
        // bandwidth in Synced Sequential, True Stereo AER, and Mono modes!).
        int lcol = clamp((int)ex, 0, (int)eye_w - 1);
        int lrow = clamp((int)(y * sy2e), 0, (int)eye_h - 1);
        uint mark = land[land_index(e, lcol, lrow)];
        float landed = ((mark & 0xffff0000u) == tag_hi) ? (float)(mark & 0xffffu) * (1.0 / 128.0) : 0.0;

        // 1. Halo-free epipolar search along the disparity ray with tighter sampling +
        //    bracketed bisection so thin silhouettes (hair, arms, pillars, fences) never
        //    slip between coarse steps or pull foreground color into disoccluded gaps.
        const int STEPS = 44;
        const float step_px = max(cap, 1.0) / (float)STEPS;
        const float near_enough = step_px * 0.5 + 0.5;
        float best_d = -1.0;
        float best_m = ex;
        bool behind_seen = false;
        float behind_m = ex;
        float behind_d = 0.0;
        float prev_t = 0.0;
        float prev_sd = disparity_at(q0 - fe * conv_px * dv);
        [loop]
        for (int ks = 0; ks <= STEPS; ++ks)
        {
            float t_d = step_px * (float)ks;
            float sm = ex + fe * (t_d - conv_px);
            float sd = disparity_at(q0 + (sm - ex) * dv);
            if (abs(sd - t_d) <= near_enough && sd > best_d)
            {
                best_d = sd;
                best_m = sm;
            }
            if (!behind_seen && sd < t_d - near_enough)
            {
                behind_seen = true;
                // 5-step bisection between the previous sample and this background sample
                // to pinpoint the clean background side of the disocclusion boundary.
                float lo = prev_t;
                float hi = t_d;
                [unroll]
                for (int bi = 0; bi < 5; ++bi)
                {
                    float mid = 0.5 * (lo + hi);
                    float md = disparity_at(q0 + (fe * (mid - conv_px)) * dv);
                    if (md < mid - 0.5)
                        hi = mid;
                    else
                        lo = mid;
                }
                float b_base = ex + fe * (hi - conv_px);
                // Sample 2 px further into background (min of 3 probes) to clear AA/DLSS fringe.
                float d_a = disparity_at(q0 + (b_base + fe * 2.0 - ex) * dv);
                float d_b = disparity_at(q0 + (b_base + fe * 3.5 - ex) * dv);
                float d_c = disparity_at(q0 + (b_base + fe * 5.0 - ex) * dv);
                behind_m = b_base + fe * 2.0;
                behind_d = d_a;
                if (d_b < behind_d) { behind_d = d_b; behind_m = b_base + fe * 3.5; }
                if (d_c < behind_d) { behind_d = d_c; behind_m = b_base + fe * 5.0; }
            }
            prev_t = t_d;
            prev_sd = sd;
        }
        if (best_d >= 0.0)
        {
            // Sub-pixel fixed-point refinement so smooth slopes (ground/roads) never stair-step.
            // Clamped within `step_px + 0.75` so it never jumps across a foreground edge.
            float s = best_m;
            [unroll]
            for (int ri = 0; ri < 4; ++ri)
            {
                float sd = disparity_at(q0 + (s - ex) * dv);
                float next_m = ex + fe * (sd - conv_px);
                if (abs(next_m - best_m) > step_px + 0.75)
                    break;
                s = next_m;
                best_d = sd;
            }
            mm = s;
            shown = best_d;
        }
        else if (behind_seen)
        {
            // Disoccluded gap: stretch the clean background surface behind the gap
            // (never a copy of the near foreground edge, eliminating halos around people!).
            mm = behind_m;
            shown = behind_d;
            hole = (fe >= 0.0) ? 1.0 : -1.0;
            hole_far_d = behind_d;
            hole_cut = behind_d + 1.0;
            hole_d = 0.0;
        }
        else
        {
            // Smooth fallback fixed-point iteration when no hit/gap was bracketed.
            float s = ex;
            float sd = disparity_at(q0);
            [unroll]
            for (int fi = 0; fi < 4; ++fi)
            {
                s = ex + fe * (sd - conv_px);
                sd = disparity_at(q0 + (s - ex) * dv);
            }
            mm = s;
            shown = sd;
        }
        // 2. Foreground occlusion check from phase 0's splat marks (strict 1.0 px check so
        //    splatted edges never overwrite clean disoccluded background pixels).
        if (landed > shown + 0.5)
        {
            float pl = ex + fe * (landed - conv_px);
            if (abs(disparity_at(q0 + (pl - ex) * dv) - landed) <= 1.0)
            {
                mm = pl;
                hole = 0.0;
            }
        }
    }

    float2 q = q0 + (mm - ex) * dv;
    bool past_edge = false;
    // The outermost rows of a generated picture hold leftovers, which show as a line once a turn
    // uncovers what lies beyond. Carry on from a little further in.
    float rim = fill ? 0.008 * (float)src_h : 0.0;
    int late_eye = e;
    float veil = 0.0;
    bool hand_left_it = false;
    [branch] if (late)
    {
        q = f;
        float2 last = float2((float)src_w, (float)src_h) - rim;
        past_edge = any(q < rim) || any(q >= last);
        if (!past_edge)
            q = late_sample(e, wr, late_eye, veil);
        past_edge = any(q < rim) || any(q >= last);
#ifdef FOR_CS_WarpHands
        hand_left_it = late_hand(e, wr, q, late_eye, veil, past_edge);
#endif
    }
    else if (carries)
    {
        q = f;
        past_edge = true;
    }
    else
        q = translated_sample(e, q0, q);
    if ((flags & F_PREDICT) != 0u && !carries)
    {
        // Conservative inverse reprojection. Taper close to silhouettes to
        // avoid dragging foreground into a different depth layer.
        float z = afw_z(dep.Load(int3(texel_at(q),0)));
        float2 proj = float2(t.x,-t.y);
        float2 move = (float2(asw_lx,asw_ly) - proj*asw_lz) / max(z+asw_lz,0.65);
        float2 delta = clamp(move*float2(src_w/(2*tw),-float(src_h)/(2*th)),-48.,48.);
        float other = afw_z(dep.Load(int3(texel_at(q+delta),0)));
        q += delta * (1-smoothstep(0.08,0.35,abs(z-other)/max(z,0.01)));
    }
    int source_eye = late_eye;
    if ((flags & F_AFW) != 0u && e == (int)(asw_stale & 3u) && !carries)
        afw_gather(e, q, source_eye);

    if (!past_edge && (q.x < 0.0 || q.x >= (float)src_w || q.y < 0.0 || q.y >= (float)src_h))
    {
        if (!whole)
        {
            write_eye(e, op, float4(0.0, 0.0, 0.0, 1.0));
            return;
        }
        past_edge = true;
    }

    float2 spp = float2(
        ((float)src_w / (2.0 * tw)) / ((float)eye_w / (left_t + right_t)),
        ((float)src_h / (2.0 * th)) / ((float)eye_h / (top_t + bot_t))
    );

    float4 c, under = 0.0;
#ifdef FOR_CS_WarpHands
    {
        bool of_hand = from_real;
        if (hand_left_it)
        {
            under_q = clamp(q, 0.0, float2((float)src_w, (float)src_h) - 1.0);
            under_eye = late_eye;
        }
        [branch] if (hand_left_it || (hand_cover < 1.0 && under_gone))
        {
            float3 from = e == 0 ? float3(asw_lx, asw_ly, asw_lz) : float3(asw_rx, asw_ry, asw_rz);
            float3 way = wr / max(-wr.z, 1e-4);
            // Near an elbow the real picture has the upper arm, which stays, and what is beside that.
            bool back = has_back();
            [branch] if (back && by_elbow(e, way))
            {
                float2 there = pair_pixel(under_eye, under_q);
                in_pair = true;
                back = skin.x > 0.5 && hand_here(under_eye, there);
                in_pair = false;
            }
            [branch] if (back)
                back = back_seen(e, way, from, under);
            [branch] if (!back)
                under = hand_left(under_eye, under_q);
        }
        else if (hand_cover < 1.0)
        {
            from_real = false;
            under = frame_at_eye(under_eye, under_q);
        }
        from_real = of_hand;
    }
#endif
    if (hand_left_it)
        c = under;
    else if (past_edge)
        c = late_edge(e, q, rim);
    else if (veil > 0.0)
        c = late_veil(e, q, veil);
    else if (hole != 0.0 && (flags & F_HOLE_MIRROR) != 0u)
    {
        // Clean background-only disocclusion inpainting (anti-double-image around people):
        // Step strictly OUTWARD into the true far background (`<= hole_far_d + 1.5`, NEVER
        // inward toward the foreground silhouette!) and verify a 3-sample neighborhood so
        // anti-aliased person/hair fringes are never copied into disoccluded background holes.
        float2 across = float2(-dv.y, dv.x) / max(e2s, 1e-4);
        float bg_cut = hole_far_d + 1.0;
        float4 sum = 0.0;
        float wsum = 0.0;
        static const float offs[5] = { 2.5, 5.5, 10.0, 16.0, 24.0 };
        static const float wgts[5] = { 0.34, 0.26, 0.18, 0.13, 0.09 };
        [unroll]
        for (int k_i = 0; k_i < 5; ++k_i)
        {
            float2 pk = q0 + (mm + hole * (hole_d + offs[k_i]) - ex) * dv;
            float dk = max(disparity_at(pk), max(disparity_at(pk + 2.0 * dv), disparity_at(pk - 2.0 * dv)));
            if (dk <= bg_cut)
            {
                sum += frame_at(pk) * wgts[k_i];
                wsum += wgts[k_i];
            }
        }
        if (wsum > 0.0)
        {
            // Light vertical neighbor blend at the clean background tap to eliminate horizontal streaks.
            float2 pb = q0 + (mm + hole * (hole_d + 4.5) - ex) * dv;
            float2 pu = pb + 3.0 * across;
            float2 pd = pb - 3.0 * across;
            if (disparity_at(pu) <= bg_cut) { sum += frame_at(pu) * 0.15; wsum += 0.15; }
            if (disparity_at(pd) <= bg_cut) { sum += frame_at(pd) * 0.15; wsum += 0.15; }
            c = sum / wsum;
        }
        else
        {
            // Vertical fallback first for thin/diagonal edges (A-pillars, poles, hair):
            // avoids horizontal smears when no close horizontal background donor is found.
            bool v_hit = false;
            float4 found_bg = frame_at(q0 + (mm + hole * (hole_d + 28.0) - ex) * dv);
            static const float voffs[5] = { 3.0, 6.0, 12.0, 20.0, 32.0 };
            [unroll]
            for (int vi = 0; vi < 5; ++vi)
            {
                float2 pvu = q + across * voffs[vi];
                if (disparity_at(pvu) <= hole_cut)
                {
                    found_bg = frame_at(pvu);
                    v_hit = true;
                    break;
                }
                float2 pvd = q - across * voffs[vi];
                if (disparity_at(pvd) <= hole_cut)
                {
                    found_bg = frame_at(pvd);
                    v_hit = true;
                    break;
                }
            }
            if (!v_hit)
            {
                // Fallback: march further outward into true background (up to 60 px) so we NEVER
                // fall back to `frame_at(q)` on the foreground person (which causes a double image!).
                [unroll]
                for (int step_i = 1; step_i <= 6; ++step_i)
                {
                    float2 ps = q0 + (mm + hole * (hole_d + 24.0 + (float)step_i * 6.0) - ex) * dv;
                    if (disparity_at(ps) <= hole_cut)
                    {
                        found_bg = frame_at(ps);
                        break;
                    }
                }
            }
            c = found_bg;
        }
        // Hole-only previous-frame background reuse (zero cost on non-hole pixels, zero extra VRAM):
        // in Depth 3D mode (`F_D3D_PRIOR`), `src_r` (t4) holds the previous frame color and `old_dep`
        // (t6) holds the previous frame depth. Only accept when the prior depth matches the clean
        // background depth AND the color stays reasonably close to our spatial background donor.
        if ((flags & (F_D3D_PRIOR | F_AER)) == F_D3D_PRIOR && hole_far_d > 0.0)
        {
            float expected_d = ((flags & F_DEPTH_INVERTED) != 0u)
                ? hole_far_d * max(near_z, 1e-4) / max(k, 1e-4)
                : (far_z * max(k - hole_far_d * near_z, 1e-4)) / max(k * (far_z - near_z), 1e-4);
            float prev_d = old_dep.Load(int3(texel_at(q0), 0)).x;
            float d_tol = max(1e-5, expected_d * 0.08);
            if (abs(prev_d - expected_d) <= d_tol)
            {
                float2 p_uv = q0 / float2((float)src_w, (float)src_h);
                float4 prev_c = src_r.SampleLevel(lin_clamp, p_uv, 0.0);
                float3 cd = prev_c.rgb - c.rgb;
                float diff2 = dot(cd, cd);
                float w = 0.85 * (1.0 - smoothstep(0.04, 0.20, diff2));
                c.rgb = lerp(c.rgb, prev_c.rgb, w);
            }
        }
    }
    else if (hole != 0.0)
    {
        // VIVR 4x4 blurred background hole fill.
        static const float cols[4] = { 2.0, 5.0, 9.0, 14.0 };
        static const float rows[4] = { -12.0, -4.0, 4.0, 12.0 };
        float2 across = float2(-dv.y, dv.x) / max(e2s, 1e-4);
        float4 sum = 0.0;
        float n = 0.0;
        for (int j = 0; j < 4; ++j)
        {
            for (int i = 0; i < 4; ++i)
            {
                float2 qs = q0 + (mm + hole * cols[i] - ex) * dv + rows[j] * across;
                if (disparity_at(qs) <= hole_cut)
                {
                    sum += frame_at(qs);
                    n += 1.0;
                }
            }
        }
        c = (n > 0.0) ? (sum / n) : frame_at(q);
    }
    else
    {
        c = frame_fine_eye(source_eye, q, spp);
        if (sharp > 0.0)
        {
            // Edge-aware FidelityFX CAS sharpening (full strength in True Stereo AER / flat mode).
            float edge_sharp = sharp;
            if ((flags & (F_FLAT | F_AER)) == 0u)
            {
                // Fast 3-tap `dmap` gradient check (avoids 3x full edge-guided `disparity_at` lookups).
                float d_c = dmap_srv.Load(int3(texel_at(q), 0)).x;
                float d_grad = max(
                    abs(dmap_srv.Load(int3(texel_at(q + 2.0 * dv), 0)).x - d_c),
                    abs(dmap_srv.Load(int3(texel_at(q - 2.0 * dv), 0)).x - d_c)
                );
                edge_sharp = sharp * (1.0 - saturate((d_grad - 2.0) * 0.25));
            }
            if (edge_sharp > 0.01)
            {
                float2 st = max(float2(1.0, 1.0), spp);
                float3 nn = frame_at_eye(source_eye, q - float2(0.0, st.y)).rgb;
                float3 so = frame_at_eye(source_eye, q + float2(0.0, st.y)).rgb;
                float3 we = frame_at_eye(source_eye, q - float2(st.x, 0.0)).rgb;
                float3 ea = frame_at_eye(source_eye, q + float2(st.x, 0.0)).rgb;
                float3 mn = min(c.rgb, min(min(nn, so), min(we, ea)));
                float3 mx = max(c.rgb, max(max(nn, so), max(we, ea)));
                float3 amp = sqrt(saturate(min(mn, 1.0 - mx) / max(mx, 1e-5)));
                float3 wgt = amp * (-1.0 / lerp(8.0, 5.0, saturate(edge_sharp)));
                c.rgb = saturate((c.rgb + (nn + so + we + ea) * wgt) / (1.0 + 4.0 * wgt));
            }
        }
    }

#ifdef FOR_CS_WarpHands
    if (hand_cover < 1.0)
        c = lerp(under, hand_own, hand_cover);
#endif

    // Both real and generated AFW outputs use the same raw per-eye foreground.
    // Include both silhouettes plus a 4-render-texel (~7-8 output px) guard band so
    // fine arm hair and alpha-tested fringes outside the opaque arm depth stay intact.
    uint near_mm = (flags & F_AFW) != 0u ? flags >> 17 : 0u;
    [branch] if (near_mm != 0u) {
        static const int2 NEAR12[12] = {
            int2(-2,0), int2(2,0), int2(0,-2), int2(0,2),
            int2(-4,0), int2(4,0), int2(0,-4), int2(0,4),
            int2(-3,-3), int2(3,-3), int2(-3,3), int2(3,3)
        };
        int2 p = texel_at(q);
        float z = max(dep.Load(int3(p,0)), old_dep.Load(int3(p,0)));
        float threshold = near_z * 1000.0 / float(near_mm);
        [unroll] for (int i=0; i<12; ++i) {
            int2 tap = clamp(p + NEAR12[i], 0, int2(rw,rh)-1);
            z = max(z,max(dep.Load(int3(tap,0)),old_dep.Load(int3(tap,0))));
        }
        [branch] if (z >= threshold) {
            float2 uv = q / float2(src_w,src_h);
            c = e == 0 ? real_l.SampleLevel(lin_clamp,uv,0) : real_r.SampleLevel(lin_clamp,uv,0);
        }
    }

    // Optical Scope / Binocular Depth of Field (active ONLY while zoomed when
    // `Scope Focus (DoF)` is Subtle/High; works live even when global `depth_of_field = off`).
    uint dof_u = (asw_stale >> 8) & 0xFFu;
    [branch] if (dof_u != 0u)
    {
        float inv_focus = asfloat(land[2]);
        if (isfinite(inv_focus) && inv_focus > 0.0)
        {
            float z_px = afw_z(dep.Load(int3(texel_at(q), 0)));
            float inv_px = 1.0 / clamp(z_px, 0.5, 1000.0);
            float focus_ref = max(inv_focus, 0.0025);
            float rel = abs(inv_px - inv_focus) / focus_ref;
            float coc = saturate((rel - 0.14) / 0.70);
            // Gentle optical soft focus (~2.5 px Subtle, ~5.2 px High at 2688x2496).
            float max_r = ((float)dof_u * (1.0 / 255.0)) * 4.5 * ((float)src_h / 2160.0);
            float r_px = coc * max_r;
            [branch] if (r_px > 0.30)
            {
                float ang0 = frac(52.9829189 * frac(dot(float2(tid.xy), float2(0.06711056, 0.00583715)))) * 6.2831853;
                float3 acc = c.rgb;
                float w_sum = 1.0;
                float2 q_max = float2((float)src_w - 1.0, (float)src_h - 1.0);
                [unroll] for (int di = 0; di < 8; ++di)
                {
                    float rad = sqrt(((float)di + 0.5) * (1.0 / 8.0)) * r_px;
                    float ang = ang0 + (float)di * 2.39996323;
                    float sn, cs_a;
                    sincos(ang, sn, cs_a);
                    float2 p_i = clamp(q + float2(cs_a, sn) * rad, float2(0.0, 0.0), q_max);
                    float z_i = afw_z(dep.Load(int3(texel_at(p_i), 0)));
                    float inv_i = 1.0 / clamp(z_i, 0.5, 1000.0);
                    float coc_i = saturate((abs(inv_i - inv_focus) / focus_ref - 0.14) / 0.70);
                    // Reject sharp foreground taps bleeding onto blurry background; allow blurry foreground overlap.
                    float w_i = (z_i < z_px * 0.90) ? coc_i : 1.0;
                    acc += frame_at_eye(source_eye, p_i).rgb * w_i;
                    w_sum += w_i;
                }
                c.rgb = lerp(c.rgb, acc / max(w_sum, 1e-4), saturate((r_px - 0.30) / 0.50));
            }
        }
    }

    if ((flags & F_HDR) != 0u)
        c.rgb = hdr_to_sdr(c.rgb);

    if (gamma_lift > 1.001)
        c.rgb = pow(max(c.rgb, 0.0), 1.0 / gamma_lift);

    c.rgb *= edge;

    // Composite separate UI plane (if larp captured one) at zero disparity, scaled inward toward
    // the center of the FOV by `ui_scale` so minimap, health, subtitles, and prompts sit inside
    // the headset's sweet spot. When the main HUD is submitted on its own 3D OpenXR quad layer
    // (`F_HAS_UI == 0 && F_FOLLOW != 0`), composite ONLY the isolated center aiming reticle here
    // so head-tracked / gamepad aiming stays dead-locked to the camera's true line of fire.
    if ((flags & (F_HAS_UI | F_FOLLOW)) != 0u && wr_ui.z < -1e-4)
    {
        float2 t_ui = float2(wr_ui.x, -wr_ui.y) / max(-wr_ui.z, 1e-6);
        bool placed = false;
        [branch] if (use_aim_hud())
        {
            float inv = asfloat(land[0]);
            if (inv >= 0.0)
            {
                float2 axis = float2(reticle_tx, reticle_ty);
                float eyeX = (e == 0 ? -0.5 : 0.5) * afw_baseline;
                float2 target = axis + (aim_intercept(axis) - float2(eyeX, 0)) * inv;
                // Inverse mapping: positive camera up is negative texture Y.
                t_ui -= float2(target.x, -target.y);
                placed = true;
            }
        }
        uint ui_w, ui_h;
        ui_tex.GetDimensions(ui_w, ui_h);
        float ui_aspect = max((float)ui_w, 1.0) / max((float)ui_h, 1.0);
        float scene_aspect = tw / max(th, 1e-6);
        // Fit the UI plane's native aspect ratio (16:9) inside the scene's tangent box (tw, th)
        // so non-16:9 headset resolutions (1.08:1, 4:3, 1:1) never squish HUD/prompts/menus.
        float2 ui_t = (scene_aspect < ui_aspect)
            ? float2(tw, tw / ui_aspect)
            : float2(th * ui_aspect, th);
        if ((flags & F_HAS_UI) != 0u)
        {
            // Place the HUD/prompts at ~2.5 m convergence during immersive 3D gameplay instead of
            // optical infinity so eyes fuse button prompts cleanly near close-up doors/NPCs/cars.
            if (!placed && (flags & F_AMBIENT_FILL) != 0u && eye_half > 1e-4)
            {
                t_ui.x += ((e == 0) ? -eye_half : eye_half) / 2.5;
            }
            float2 raw_uv = (t_ui / ui_t + 1.0) * 0.5;
            // While aiming, the aim point replaces the Lazy/Room HUD anchor.
            float2 ui_uv = (flags & F_FOLLOW) != 0u ? raw_uv - (placed ? float2(0, 0) : unpack_h2(asuint(ui_scale)))
                : (raw_uv - 0.5) / max(ui_scale, 0.25) + 0.5;
            if (ui_uv.x >= 0.0 && ui_uv.x <= 1.0 && ui_uv.y >= 0.0 && ui_uv.y <= 1.0)
            {
                float4 h = ui_tex.SampleLevel(lin_clamp, ui_uv, 0.0);
                // The native marker includes translucent outlines and moving ticks.
                // Cut the central HUD patch only while drawing its replacement.
                if (hide_game_marker(ui_uv, h))
                    h = 0.0;
                if (is_letterbox_bar(ui_uv, h))
                    h = 0.0;
                c.rgb = c.rgb * (1.0 - h.a) + h.rgb;
            }
        }
        else if ((flags & F_HIDE_UI_CENTER) == 0u)
        {
            // Split-Reticle mode: main HUD lives on the 3D OpenXR quad; keep only the isolated
            // center aiming dot/crosshair dead-locked on camera center (or 3D aim depth when
            // `use_aim_hud()` placed it) at `ui_scale` pinpoint size.
            float2 raw_uv = (t_ui / ui_t + 1.0) * 0.5;
            float2 ui_uv = (raw_uv - 0.5) / max(ui_scale, 0.25) + 0.5;
            if (all(abs(ui_uv - 0.5) < SPLIT_RETICLE_HALF))
            {
                float4 bg_sample;
                if (is_isolated_center_reticle(bg_sample))
                {
                    float4 h = ui_tex.SampleLevel(lin_clamp, ui_uv, 0.0);
                    if (h.a > bg_sample.a + 0.01)
                        c.rgb = c.rgb * (1.0 - h.a) + h.rgb;
                }
            }
        }
    }

    // VR hand markers (VIVR M3a): a sphere at each tracked controller and a 15 cm pointer along the
    // right hand's aim, drawn in this eye's own view (eye at -/+ eye_half on the head's x axis).
    if ((flags & F_HANDS) != 0u)
    {
        float3 eye_o = float3(e == 0 ? -eye_half : eye_half, 0.0, 0.0);
        float2 px = ray.xy; // this pixel's tangent (ray.z = -1)
        float2 rcxy = unpack_h2(hand_r0);
        float2 rz_tx = unpack_h2(hand_r1);
        float2 tyz = unpack_h2(hand_r2);
        float3 rc = float3(rcxy, rz_tx.x) - eye_o;
        float3 rt = float3(rz_tx.y, tyz.x, tyz.y) - eye_o;
        float2 lcxy = unpack_h2(hand_l0);
        float3 lc = float3(lcxy, unpack_h2(hand_l1).x) - eye_o;
        float cover = 0.0;
        float rim = 0.0;
        // With 8 there are marks on what the hands can take instead, `hand_r0` of them in
        // `land`: a small open hand with a dark outline, larger and pink for those in reach. Two
        // of kind 2 and 3 are the end and the tip of a blue arrow.
        float mode = (flags & F_RETICLE) != 0u ? 0.0 : unpack_h2(hand_l1).y;
        bool marks = mode > 7.5;
        if (marks)
        {
            uint count = min(hand_r0, 32u);
            [loop]
            for (uint mi = 0; mi < count; ++mi)
            {
                uint word = LAND_MARKS + 2u * mi;
                float2 zn = unpack_h2(land[word + 1u]);
                float3 m3 = float3(unpack_h2(land[word]), zn.x) - eye_o;
                if (zn.y > 1.5)
                {
                    float3 t3 = float3(unpack_h2(land[word + 2u]), unpack_h2(land[word + 3u]).x) - eye_o;
                    ++mi;
                    float2 start = m3.xy / -m3.z;
                    float2 way = t3.xy / -t3.z - start;
                    // Seen from its end it keeps enough of its length to be read.
                    float far = max(length(way), 0.03);
                    way = length(way) > 1e-4 ? normalize(way) : float2(0.0, -1.0);
                    float2 at = float2(dot(px - start, way), abs(dot(px - start, float2(-way.y, way.x))));
                    float wide = clamp(0.0045 / -m3.z, 0.05 * far, 0.12 * far);
                    float head = min(4.5 * wide, 0.55 * far);
                    float shaft = max(at.y - wide, max(-at.x, at.x - far + head));
                    float tip = max((at.y - 2.6 * wide * (far - at.x) / head) * 0.8, far - head - at.x);
                    float off = min(shaft, tip);
                    float soft = (left_t + right_t) / (float)eye_w;
                    c.rgb *= 1.0 - 0.60 * saturate((0.6 * wide - off) / max(soft, 0.4 * wide) + 0.5);
                    c.rgb = lerp(c.rgb, float3(0.16, 0.52, 1.0), 0.95 * saturate(0.5 - off / soft));
                }
                else if (m3.z < -0.05)
                {
                    bool held = zn.y > 0.5;
                    // As large as on the thing itself, but never too small to see.
                    float size = max((held ? 0.009 : 0.0065) / -m3.z, held ? 0.0072 : 0.0052);
                    float2 at = (px - m3.xy / -m3.z) / size;
                    if (dot(at, at) < 2.6)
                    {
                        float soft = (left_t + right_t) / ((float)eye_w * size);
                        float off = hand_shape(at);
                        c.rgb *= 1.0 - 0.60 * saturate((0.16 - off) / max(soft, 0.12) + 0.5);
                        c.rgb = lerp(c.rgb, held ? float3(1.0, 0.36, 0.61) : float3(1.0, 1.0, 1.0), 0.92 * saturate(0.5 - off / soft));
                    }
                }
            }
        }
        [unroll]
        for (int hi = 0; hi < 2; ++hi)
        {
            float3 c3 = hi == 0 ? rc : lc;
            if (c3.z < -0.05 && !marks)
            {
                float2 ct = c3.xy / -c3.z;
                float rad = 0.022 / -c3.z;
                float dd = length(px - ct);
                cover = max(cover, 1.0 - smoothstep(rad * 0.80, rad, dd));
                rim = max(rim, smoothstep(rad * 0.55, rad * 0.80, dd) * (1.0 - smoothstep(rad * 0.80, rad, dd)));
            }
        }
        if (rc.z < -0.05 && rt.z < -0.05 && !marks)
        {
            float2 a2 = rc.xy / -rc.z;
            float2 b2 = rt.xy / -rt.z;
            float2 ab = b2 - a2;
            float u = saturate(dot(px - a2, ab) / max(dot(ab, ab), 1e-10));
            float zl = lerp(-rc.z, -rt.z, u);
            float wl = 0.004 / max(zl, 0.05);
            float dl = length(px - (a2 + ab * u));
            cover = max(cover, 1.0 - smoothstep(wl * 0.6, wl, dl));
        }
        if (cover > 0.0)
        {
            float3 tint = lerp(float3(0.20, 0.85, 1.00), float3(0.05, 0.25, 0.35), rim);
            c.rgb = lerp(c.rgb, tint, cover * 0.85);
        }
    }

    c.rgb *= 1.0 - title_fade();

    // The crosshair, at the distance of what is aimed at: a red dot and four marks, with a dark
    // outline. `how` is one over that distance, plus 4 for the large one, negative for a dot alone.
    if ((flags & F_RETICLE) != 0u)
    {
        float how = unpack_h2(hand_l1).y;
        bool large = how > 3.0;
        float size = large ? 1.8 : 1.2;
        float eye_conv = eye_half * (abs(how) - (large ? 4.0 : 0.0));
        // It is placed for the head: the picture itself may have been drawn looking further down, and
        // with F_LATE `wr` has the axes of the older head it was drawn for, where the crosshair would
        // slide along with each turn.
        float3 look = late ? ray : wr_ui;
        // It faces the eye as if on a ball around the head: on a flat plane it would look stretched and
        // turned away wherever the eyes do not look straight ahead.
        float3 to = float3(reticle_tx + (e == 0 ? eye_conv : -eye_conv), reticle_ty, -1.0);
        float3 side = normalize(float3(1.0, 0.0, to.x)), up = normalize(cross(side, to));
        float2 dp = abs(float2(dot(look, side), dot(look, up))) * length(to) / (max(dot(look, to), 1e-6) * size);
        if (max(dp.x, dp.y) < 0.024)
        {
            float px = (left_t + right_t) / ((float)eye_w * size);
            float off = length(dp) - 0.0022;
            if (how >= 0.0)
            {
                float2 m = dp.x > dp.y ? dp : dp.yx; // along the mark, across it
                float2 o = float2(abs(m.x - 0.0145) - 0.0045, m.y - 0.0010);
                off = min(off, length(max(o, 0.0)) + min(max(o.x, o.y), 0.0));
            }
            c.rgb *= 1.0 - 0.75 * saturate((0.0012 - off) / px + 0.5);
            c.rgb = lerp(c.rgb, float3(1.0, 0.025, 0.025), saturate(0.5 - off / px));
        }
    }

    if ((flags & F_SCOPE) != 0u)
        c.rgb = through_scope(c.rgb, t / th, (left_t + right_t) / ((float)eye_w * th), hand_l0);
    if (edge_fade < -1.0)
    {
        // From the edge of the view inwards, the same way from the middle for both eyes.
        float clear = lerp(1.7, 0.42, -1.0 - edge_fade);
        c.rgb *= 1.0 - smoothstep(clear, clear * 1.7, length(t));
    }

    if ((flags & F_OUT_LINEAR) != 0u)
    {
        // Runtime gave a linear swapchain format: convert sRGB -> linear so compositor does not double-gamma.
        float3 s = saturate(c.rgb);
        c.rgb = lerp(s / 12.92, pow((s + 0.055) / 1.055, 2.4), step(0.04045, s));
    }

    write_eye(e, op, float4(saturate(c.rgb), 1.0));
}

// ---------------------------------------------------------------------------
// Phase 2: Clear `land` buffer on tag wrap or initial allocation.
// ---------------------------------------------------------------------------
[numthreads(8, 8, 1)]
void CS_Clear(uint3 tid : SV_DispatchThreadID)
{
    if (tid.x >= 2u * eye_w || tid.y >= eye_h)
        return;
    land[LAND_HEAD + tid.y * (2u * eye_w) + tid.x] = 0u;
}

// ---------------------------------------------------------------------------
// Phase 3: Prepare the 3D OpenXR HUD / Menu quad swapchain (`eye_l` u2).
// - Gameplay HUD mode (`F_HAS_UI == 0`): copies `ui_tex` (t2) with transparency, strips
//   cinematic black letterbox bars, and masks out the center aiming reticle when either
//   motion-aim (`F_HIDE_UI_CENTER`) or Split-Reticle (`F_FOLLOW`) is active.
// - 3D Menu / Map Panel mode (`F_HAS_UI != 0`): composites `src` (t0, HDR->SDR + gamma)
//   and `ui_tex` (t2, if bound) at matching UV into an opaque 4K 3D panel so Pause Menu,
//   Main Menu, and 3D Pause Map terrain + blips stay 100% aligned and razor-sharp.
// ---------------------------------------------------------------------------
[numthreads(8, 8, 1)]
void CS_HudQuad(uint3 tid : SV_DispatchThreadID)
{
    if (tid.x >= eye_w || tid.y >= eye_h)
        return;

    float2 uv = (float2(tid.xy) + 0.5) / float2(eye_w, eye_h);

    if ((flags & F_HAS_UI) != 0u)
    {
        float2 src_uv = uv;
        bool in_src = true;
        if ((flags & F_FLAT) != 0u)
        {
            // Photo Studio mode: preserve `src`'s native aspect (pillarbox/letterbox inside the
            // 16:9 panel) so the live viewfinder has zero stretch and matches saved PNGs 1:1.
            uint sw, sh;
            src.GetDimensions(sw, sh);
            float src_aspect = float(max(sw, 1u)) / float(max(sh, 1u));
            float dst_aspect = float(max(eye_w, 1u)) / float(max(eye_h, 1u));
            if (src_aspect < dst_aspect - 0.01)
            {
                src_uv.x = (uv.x - 0.5) * (dst_aspect / src_aspect) + 0.5;
                in_src = (src_uv.x >= 0.0 && src_uv.x <= 1.0);
            }
            else if (src_aspect > dst_aspect + 0.01)
            {
                src_uv.y = (uv.y - 0.5) * (src_aspect / dst_aspect) + 0.5;
                in_src = (src_uv.y >= 0.0 && src_uv.y <= 1.0);
            }
        }
        float4 c = in_src ? src.SampleLevel(lin_clamp, src_uv, 0.0) : float4(0.0, 0.0, 0.0, 1.0);
        if (in_src)
        {
            if ((flags & F_HDR) != 0u)
                c.rgb = hdr_to_sdr(c.rgb);
            if (gamma_lift > 1.001)
                c.rgb = pow(max(c.rgb, 0.0), 1.0 / gamma_lift);
        }
        uint ui_w, ui_h;
        ui_tex.GetDimensions(ui_w, ui_h);
        if (ui_w > 1u && ui_h > 1u)
        {
            float4 h = ui_tex.SampleLevel(lin_clamp, uv, 0.0);
            c.rgb = c.rgb * (1.0 - h.a) + h.rgb;
        }
        if ((flags & F_OUT_LINEAR) != 0u)
        {
            float3 s = saturate(c.rgb);
            c.rgb = lerp(s / 12.92, pow((s + 0.055) / 1.055, 2.4), step(0.04045, s));
        }
        eye_l[tid.xy] = float4(saturate(c.rgb), 1.0);
        return;
    }

    float4 h = ui_tex.SampleLevel(lin_clamp, uv, 0.0);

    if (hide_game_marker(uv, h))
    {
        h = 0.0;
    }
    else if ((flags & F_FOLLOW) != 0u && all(abs(uv - 0.5) < SPLIT_RETICLE_HALF))
    {
        float4 bg_sample;
        if (is_isolated_center_reticle(bg_sample))
            h = bg_sample;
    }

    if (is_letterbox_bar(uv, h))
        h = 0.0;

    // Only what stands on the veil is left here. Its colour is there already, black adds none.
    float v = title_fade();
    if (v > 0.0)
        h.a = saturate(1.0 - (1.0 - h.a) / max(1.0 - v, 1e-3));

    if ((flags & F_OUT_LINEAR) != 0u && h.a > 1e-4)
    {
        float3 s = saturate(h.rgb / h.a);
        float3 lin = lerp(s / 12.92, pow((s + 0.055) / 1.055, 2.4), step(0.04045, s));
        h.rgb = lin * h.a;
    }

    eye_l[tid.xy] = saturate(h);
}
