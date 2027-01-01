// A picture between two real ones, by the title's own motion (between.rs).
cbuffer Constants : register(b0) {
    float2 render;      // texels of motion and depth that are drawn on
    float2 jitter;      // a texel shows the place in the picture this many texels further on
    float2 before_jitter;
    float2 motion_uv;   // the title's motion vectors in shares of the picture
    float2 depth_size;  // of the whole depth texture
    float2 size;        // of the picture
    float left;         // how much of the way from the picture before to the real one is left
    float near_z;
    float far_z;
    uint inverted;
    uint marked;        // tints where each pixel is from, to look at
};
Texture2D<float4> real : register(t0);
Texture2D<float4> before : register(t1);
Texture2D<float2> motion : register(t2);
Texture2D<float> depth : register(t3);
Texture2D<float> before_depth : register(t4);
Texture2D<float4> near_tiles : register(t5);
Texture2D<float4> far_tiles : register(t6);
SamplerState smooth : register(s0);

static const uint TILE = 32;

void VS(uint id : SV_VertexID, out float4 pos : SV_Position, out float2 uv : TEXCOORD0) {
    uv = float2((id << 1) & 2, id & 2);
    pos = float4(uv * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
}

// Nearer is more, 1 / metres.
float4 nearness(float4 d) {
    return inverted != 0u ? d / near_z : (far_z - d * (far_z - near_z)) / (near_z * far_z);
}
float2 moves(int2 texel) {
    return motion.Load(int3(texel, 0)) * motion_uv;
}

struct Layers {
    float4 front : SV_Target0;  // motion of the nearest, how near
    float4 back : SV_Target1;   // and of the furthest
};

// What moves in front and what behind, for each tile.
Layers PS_Tiles(float4 pos : SV_Position, float2 uv : TEXCOORD0) {
    int2 first = int2(pos.xy) * int(TILE), last = int2(render) - 1;
    float2 most = float2(-1.0, 1e9);
    int4 at = first.xyxy;
    [loop] for (uint i = 0; i < TILE * TILE / 4; ++i) {
        int2 p = first + 2 * int2(uint2(i % (TILE / 2), i / (TILE / 2)));
        if (any(p > last)) continue;
        float4 n = nearness(depth.Gather(smooth, float2(min(p, last - 1) + 1) / depth_size));
        float high = max(max(n.x, n.y), max(n.z, n.w)), low = min(min(n.x, n.y), min(n.z, n.w));
        // Gather's order: below left, below right, above right, above left.
        if (high > most.x) {
            most.x = high;
            at.xy = p + (high == n.x ? int2(0, 1) : high == n.y ? int2(1, 1) : high == n.z ? int2(1, 0) : int2(0, 0));
        }
        if (low < most.y) {
            most.y = low;
            at.zw = p + (low == n.x ? int2(0, 1) : low == n.y ? int2(1, 1) : low == n.z ? int2(1, 0) : int2(0, 0));
        }
    }
    Layers o;
    o.front = float4(moves(min(at.xy, last)), most.x, 0.0);
    o.back = float4(moves(min(at.zw, last)), most.y, 0.0);
    return o;
}

// The same with the tiles around it: further for what is in front, it moves the most.
Layers PS_Wide(float4 pos : SV_Position, float2 uv : TEXCOORD0) {
    int2 last = int2((uint2(render) + TILE - 1) / TILE) - 1;
    Layers o;
    o.front = float4(0.0, 0.0, -1.0, 0.0);
    o.back = float4(0.0, 0.0, 1e9, 0.0);
    [unroll] for (int y = -2; y <= 2; ++y) {
        [unroll] for (int x = -2; x <= 2; ++x) {
            int3 p = int3(clamp(int2(pos.xy) + int2(x, y), 0, last), 0);
            float4 front = near_tiles.Load(p), back = far_tiles.Load(p);
            if (front.z > o.front.z) o.front = front;
            if (max(abs(x), abs(y)) < 2 && back.z < o.back.z) o.back = back;
        }
    }
    return o;
}

// The motion of what the real picture has at `q`, and how near it is. The nearest of the texels
// around: the soft edge of a thing goes with it.
float3 surface(float2 q) {
    float2 at = clamp(q * render - jitter, 0.5, render - 0.51);
    float4 n = nearness(depth.Gather(smooth, at / depth_size));
    float high = max(max(n.x, n.y), max(n.z, n.w));
    int2 p = int2(at - 0.5) + (high == n.x ? int2(0, 1) : high == n.y ? int2(1, 1) : high == n.z ? int2(1, 0) : int2(0, 0));
    return float3(moves(p), high);
}

bool inside(float2 uv) {
    return all(uv > 0.0) && all(uv < 1.0);
}

// Where the real picture has what is at `uv` now, if it moves about like `guess`: how near it is
// there, less than nothing if that is outside the picture and LOST if there is no such place.
static const float LOST = -1e9;
float follow(float2 uv, float2 guess, out float2 q) {
    q = uv - guess * left;
    float3 s = 0.0;
    [unroll] for (int i = 0; i < 4; ++i) {
        s = surface(q);
        float2 next = uv - s.xy * left;
        // Found: it leads back here.
        if (all(abs(next - q) * render < 0.5)) {
            q = next;
            return inside(q) ? s.z : -max(s.z, 1e-6);
        }
        q = next;
    }
    return LOST;
}
// How near the nearest around `uv` was in the picture before.
float was_near(float2 uv) {
    float2 at = clamp(uv * render - before_jitter, 0.5, render - 0.51);
    float4 n = nearness(before_depth.Gather(smooth, at / depth_size));
    return max(max(n.x, n.y), max(n.z, n.w));
}

// What nothing near hides at `q` of the real picture: what is beside the nearest edge of that goes on
// there, mirrored at the edge. Nearer than `most` is the near thing.
float2 behind(float2 q, float most) {
    static const float2 AXES[4] = { float2(0.0, 1.0), float2(0.0, -1.0), float2(1.0, 0.0), float2(-1.0, 0.0) };
    float2 way = 0.0;
    float edge = 0.0, r = 2.0;
    [loop] for (int i = 0; i < 6 && edge == 0.0; ++i) {
        float nearer = i == 0 ? 0.0 : r;
        r *= 2.0;
        [unroll] for (int k = 0; k < 4; ++k) {
            float2 axis = AXES[k] / render;
            if (!inside(q + axis * r) || surface(q + axis * r).z > most) continue;
            float inner = nearer, outer = r;
            [unroll] for (int j = 0; j < 5; ++j) {
                float mid = 0.5 * (inner + outer);
                if (surface(q + axis * mid).z <= most) outer = mid; else inner = mid;
            }
            if (edge == 0.0 || outer < edge) { edge = outer; way = axis; }
        }
    }
    float2 mirrored = q + way * (2.0 * edge + 1.0);
    return inside(mirrored) && surface(mirrored).z <= most ? mirrored : q + way * (edge + 1.0);
}

// Soft between pixels, but as sharp as they are.
float4 sharp(Texture2D<float4> from, float2 uv) {
    float2 p = uv * size, base = floor(p - 0.5) + 0.5, f = p - base;
    float2 w0 = f * (-0.5 + f * (1.0 - 0.5 * f)), w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    float2 w2 = f * (0.5 + f * (2.0 - 1.5 * f)), w3 = f * f * (-0.5 + 0.5 * f);
    float2 w12 = w1 + w2, mid = (base + w2 / w12) / size, low = (base - 1.0) / size, high = (base + 2.0) / size;
    float4 c = from.SampleLevel(smooth, mid, 0.0) * w12.x * w12.y;
    float all_of = w12.x * w12.y;
    c += from.SampleLevel(smooth, float2(mid.x, low.y), 0.0) * w12.x * w0.y; all_of += w12.x * w0.y;
    c += from.SampleLevel(smooth, float2(low.x, mid.y), 0.0) * w0.x * w12.y; all_of += w0.x * w12.y;
    c += from.SampleLevel(smooth, float2(high.x, mid.y), 0.0) * w3.x * w12.y; all_of += w3.x * w12.y;
    c += from.SampleLevel(smooth, float2(mid.x, high.y), 0.0) * w12.x * w3.y; all_of += w12.x * w3.y;
    return saturate(c / all_of);
}
float4 mark(float4 c, float3 tint) {
    return marked != 0u ? float4(lerp(c.rgb, tint, 0.35), c.a) : c;
}

// Where what belongs at `uv` is: in the real picture or in the one before.
struct Found {
    float2 at;
    bool old;
    float3 tint;
};
Found find(float2 uv) {
    int3 tile = int3(uv * render / (float)TILE, 0);
    float4 front = near_tiles.Load(tile), back = far_tiles.Load(tile);
    float2 q, other;
    float best = follow(uv, surface(uv).xy, q);
    // Where everything moves alike there is nothing else to find.
    [branch] if (any(abs((front.xy - back.xy) * left) * render > 0.5)) {
        float n = follow(uv, front.xy, other);
        if (n > best) { best = n; q = other; }
        [branch] if (best < 0.0) {
            n = follow(uv, back.xy, other);
            if (n > best) { best = n; q = other; }
        }
    }
    Found f;
    f.at = q;
    f.old = false;
    f.tint = float3(0.0, 1.0, 0.0);
    [branch] if (best < 0.0) {
        // It has left the picture since, or something has come over it: the picture before still has it.
        bool lost = best <= LOST;
        float2 was = lost ? uv + back.xy * (1.0 - left) : uv + (uv - q) / left * (1.0 - left);
        float most = lost ? lerp(back.z, front.z, 0.5) : -1.3 * best;
        f.old = inside(was) && was_near(was) <= most;
        f.at = was;
        f.tint = float3(0.0, 0.0, 1.0);
        // Neither has it.
        [branch] if (!f.old) {
            f.at = saturate(lost ? behind(uv - back.xy * left, most) : q);
            f.tint = float3(1.0, 0.0, 0.0);
        }
    }
    return f;
}

float4 PS(float4 pos : SV_Position, float2 uv : TEXCOORD0) : SV_Target {
    Found f = find(uv);
    float4 c;
    [branch] if (f.old) c = sharp(before, f.at);
    else c = sharp(real, f.at);
    return mark(c, f.tint);
}

// The depth of the same picture. Its texels show their own places in it, without a jitter.
float PS_Depth(float4 pos : SV_Position, float2 uv : TEXCOORD0) : SV_Target {
    Found f = find(uv);
    int3 p = int3(clamp(f.at * render - (f.old ? before_jitter : jitter), 0.5, render - 0.5), 0);
    return f.old ? before_depth.Load(p) : depth.Load(p);
}
