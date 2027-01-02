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
    uint clean;         // by where each texel lands (ini `clean_edges`), not by the search there was before
    float2 other_jitter;
    float apart;        // how much further to the right something a metre away is for the other eye, in shares
                        // of the picture. Nothing is asked of the other eye with 0.
    int fringe;         // so many texels beside something nearer still have some of its colour
};
Texture2D<float4> real : register(t0);
Texture2D<float4> before : register(t1);
Texture2D<float2> motion : register(t2);
Texture2D<float> depth : register(t3);
Texture2D<float> before_depth : register(t4);
Texture2D<float4> near_tiles : register(t5);
Texture2D<float4> far_tiles : register(t6);
Texture2D<uint> landed : register(t7);
// The real picture of the other eye and its depth.
Texture2D<float4> other : register(t8);
Texture2D<float> other_depth : register(t9);
RWTexture2D<uint> lands : register(u0);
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

// Where each texel of the real picture is now. In front of the others stays what is nearest: how near
// it is, in steps of less than a thousandth, and by how many texels it came.
static const int FURTHEST = 255;
static const float STEPS = 16382.0;
// How unlike things move in a tile and around it (PS_Wide): not at all, a tile further on, or near by.
// Where they do not, nothing has to land.
static const float NEXT_TO = 1.0, UNLIKE = 2.0;
float unlike(int2 texel) {
    return far_tiles.Load(int3(texel / int(TILE), 0)).w;
}
[numthreads(8, 8, 1)]
void CS_Clear(uint3 id : SV_DispatchThreadID) {
    [branch] if (unlike(int2(id.xy)) >= NEXT_TO) lands[id.xy] = 0u;
}
// What is beside something nearer has some of its colour: the title's pictures are soft there, and its
// depth is not. Where the near thing goes on by itself that would stay behind as a line beside it.
static const int2 ROUND[8] = { int2(1, 0), int2(-1, 0), int2(0, 1), int2(0, -1), int2(1, 1), int2(-1, 1), int2(1, -1), int2(-1, -1) };
static const float BESIDE = 0.85;
bool left_behind(int2 p, int2 last, float near) {
    [loop] for (int r = 1; r <= fringe; ++r) {
        [unroll] for (int k = 0; k < 8; ++k) {
            int2 q = clamp(p + ROUND[k] * r, 0, last);
            [branch] if (nearness(depth.Load(int3(q, 0)).xxxx).x * BESIDE > near && any(abs((moves(q) - moves(p)) * left) * render > 0.5)) return true;
        }
    }
    return false;
}
[numthreads(8, 8, 1)]
void CS_Land(uint3 id : SV_DispatchThreadID) {
    int2 p = int2(id.xy), last = int2(render) - 1;
    if (any(p > last)) return;
    float4 own = far_tiles.Load(int3(p / int(TILE), 0));
    // All of it goes the same way, to where all goes the same way.
    [branch] if (own.w < NEXT_TO) {
        float2 there = float2(p) + own.xy * left * render;
        if (any(there < 0.0) || any(there >= render) || unlike(int2(there)) < NEXT_TO) return;
    }
    int2 to = int2(floor(float2(p) + 0.5 + jitter + moves(p) * left * render)), by = to - p;
    if (any(abs(by) > FURTHEST) || any(to < 0) || any(to > last)) return;
    float near = nearness(depth.Load(int3(p, 0)).xxxx).x;
    [branch] if (fringe > 0 && left_behind(p, last, near)) return;
    uint steps = uint(saturate((log2(max(near, 1e-5)) + 14.0) / 19.0) * STEPS) + 1u;
    InterlockedMax(lands[to], steps << 18 | uint(by.x + 256) << 9 | uint(by.y + 256));
}
// The texel of the real picture that landed in `t`, if any did.
int2 whence(int2 t, uint v) {
    return t - (int2(v >> 9 & 511u, v & 511u) - 256);
}
bool came(int2 t, out int2 p) {
    float4 tile = far_tiles.Load(int3(t / int(TILE), 0));
    [branch] if (tile.w < NEXT_TO) {
        p = t - int2(round(tile.xy * left * render));
        return all(t >= 0) && all(t < int2(render)) && all(p >= 0) && all(p < int2(render));
    }
    uint v = landed.Load(int3(t, 0));
    p = whence(t, v);
    return v != 0u;
}

struct Layers {
    float4 front : SV_Target0;  // motion of the nearest, how near, and how unlike the motions are
    float4 back : SV_Target1;   // and of the furthest
};

// What moves in front and what behind, for each tile.
Layers PS_Tiles(float4 pos : SV_Position, float2 uv : TEXCOORD0) {
    int2 first = int2(pos.xy) * int(TILE), last = int2(render) - 1;
    float2 most = float2(-1.0, 1e9), least = 1e9, top = -1e9;
    int4 at = first.xyxy;
    [loop] for (uint i = 0; i < TILE * TILE / 4; ++i) {
        int2 p = first + 2 * int2(uint2(i % (TILE / 2), i / (TILE / 2)));
        if (any(p > last)) continue;
        float2 m = moves(p) * render;
        least = min(least, m);
        top = max(top, m);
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
    o.front = float4(moves(min(at.xy, last)), most.x, max(top.x - least.x, top.y - least.y));
    o.back = float4(moves(min(at.zw, last)), most.y, 0.0);
    return o;
}

// The same with the tiles around it: further for what is in front, it moves the most. And whether they
// move so unlike that it is seen.
Layers PS_Wide(float4 pos : SV_Position, float2 uv : TEXCOORD0) {
    int2 last = int2((uint2(render) + TILE - 1) / TILE) - 1;
    Layers o;
    o.front = float4(0.0, 0.0, -1.0, 0.0);
    o.back = float4(0.0, 0.0, 1e9, 0.0);
    float2 least = 1e9, most = -1e9;
    float spread = 0.0;
    [unroll] for (int y = -3; y <= 3; ++y) {
        [unroll] for (int x = -3; x <= 3; ++x) {
            int3 p = int3(clamp(int2(pos.xy) + int2(x, y), 0, last), 0);
            float4 front = near_tiles.Load(p), back = far_tiles.Load(p);
            least = min(least, min(front.xy, back.xy));
            most = max(most, max(front.xy, back.xy));
            spread = max(spread, front.w);
            int away = max(abs(x), abs(y));
            if (away > 2) continue;
            if (front.z > o.front.z) o.front.xyz = front.xyz;
            o.front.w = max(o.front.w, front.w);
            if (away < 2 && back.z < o.back.z) o.back = back;
        }
    }
    // What is near by is a part of what is a tile further on.
    bool near_by = any(abs((o.front.xy - o.back.xy) * left) * render > 0.5) || o.front.w * abs(left) > 1.0;
    bool next_to = any((most - least) * abs(left) * render > 0.5) || spread * abs(left) > 1.0;
    o.back.w = near_by ? UNLIKE : next_to ? NEXT_TO : 0.0;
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

// At an outline a pixel shows a little of both things, and it is drawn with what is behind. So what is
// beside something nearer is taken a little further from it. `at` in texels of that picture's depth.
static const float ALIKE = 0.85;
// The same in steps of where they landed.
static const uint ONE_THING = 200u;
static const float EDGE = 0.25;
static const float ASIDE = 1.25;
float one(Texture2D<float> from, int2 p) {
    return nearness(from.Load(int3(clamp(p, 0, int2(render) - 1), 0)).xxxx).x;
}
float2 clear_of(Texture2D<float> from, float2 at, out bool edge) {
    int2 p = int2(floor(at));
    float near = one(from, p);
    float2 to = 0.0;
    edge = false;
    [unroll] for (int i = 0; i < 9; ++i) {
        int2 by = int2(i % 3 - 1, i / 3 - 1);
        float n = one(from, p + by);
        edge = edge || n < ALIKE * near || n * ALIKE > near;
        if (n * ALIKE > near) to -= float2(by);
    }
    [branch] if (any(to != 0.0)) {
        float2 aside = at + to / max(abs(to.x), abs(to.y)) * ASIDE;
        float n = one(from, int2(floor(aside)));
        if (n * ALIKE <= near && n >= ALIKE * near) return aside;
    }
    return at;
}
// The same for what fills in where something near went away: clear of all it may have left there.
float2 far_from(Texture2D<float> from, float2 at) {
    bool edge;
    [branch] if (fringe <= 0) return clear_of(from, at, edge);
    int2 p = int2(floor(at));
    float near = one(from, p);
    float2 to = 0.0;
    int closest = 9;
    [loop] for (int r = 1; r <= fringe; ++r) {
        [unroll] for (int k = 0; k < 8; ++k) {
            if (one(from, p + ROUND[k] * r) * ALIKE > near) { to -= float2(ROUND[k]) / float(r); closest = min(closest, r); }
        }
    }
    [branch] if (any(to != 0.0)) {
        float2 aside = at + to / max(abs(to.x), abs(to.y)) * (float(fringe - closest) + ASIDE);
        float n = one(from, int2(floor(aside)));
        if (n * ALIKE <= near && n >= ALIKE * near) return aside;
    }
    return at;
}

// What of the real picture lies over `uv` now, the nearest first: where it is there, and how much of the
// pixel it covers. At its outline something else is seen beside it: `rest`, if `behind`.
struct Over {
    float2 at, rest;
    float much;
    bool behind;
};
float2 taken(int2 p, float2 off) {
    bool edge;
    float2 aside = clear_of(depth, float2(p) + 0.5, edge);
    return (aside + jitter + (edge ? clamp(off, -EDGE, EDGE) : off)) / render;
}
Over over(float2 uv) {
    float2 at = uv * render, off[9];
    int2 from[9];
    float near[9], most = -1.0;
    uint v[9], high_v = 0u, low_v = 0xffffffffu;
    int i;
    [unroll] for (i = 0; i < 9; ++i) {
        v[i] = landed.Load(int3(int2(at) + int2(i % 3 - 1, i / 3 - 1), 0));
        high_v = max(high_v, v[i]);
        low_v = min(low_v, v[i]);
    }
    Over o;
    o.at = o.rest = uv;
    o.much = 0.0;
    o.behind = false;
    // Inside of one thing it is the one that landed here.
    [branch] if (low_v != 0u && (high_v >> 18) - (low_v >> 18) < ONE_THING) {
        o.at = uv - moves(whence(int2(at), v[4])) * left;
        o.much = 1.0;
        return o;
    }
    [unroll] for (i = 0; i < 9; ++i) {
        near[i] = -1.0;
        off[i] = 9.0;
        from[i] = 0;
        [branch] if (v[i] != 0u) {
            int2 p = whence(int2(at) + int2(i % 3 - 1, i / 3 - 1), v[i]);
            off[i] = at - (float2(p) + 0.5 + jitter + moves(p) * left * render);
            from[i] = p;
            near[i] = exp2(float((v[i] >> 18) - 1u) * (19.0 / STEPS) - 14.0);
            most = max(most, near[i]);
        }
    }
    // Each texel covers what is around its place, less and less up to the next one.
    float2 low = 9.0, high = -9.0;
    float all_of = 0.0, best = 9.0, next = -1.0;
    int which = 0, count = 0;
    [unroll] for (i = 0; i < 9; ++i) {
        if (near[i] < 0.0) continue;
        float2 a = saturate(1.0 - abs(off[i]));
        all_of += a.x * a.y;
        if (near[i] >= ALIKE * most) {
            o.much += a.x * a.y;
            ++count;
            low = min(low, off[i]);
            high = max(high, off[i]);
            float away = max(abs(off[i].x), abs(off[i].y));
            if (away < best) { best = away; which = i; }
        } else {
            next = max(next, near[i]);
        }
    }
    // Between the texels of a thing that comes closer there is a little room.
    bool whole = (next < 0.0 || count >= 7) && all(low < 0.0) && all(high > 0.0);
    o.much = whole ? 1.0 : saturate(o.much / max(all_of, 1.0));
    if (o.much > 0.0) o.at = taken(from[which], off[which]);
    // What is behind it, the nearest that lies there, or else the one that is closest.
    [branch] if (o.much < 0.98 && next >= 0.0) {
        float limit = ALIKE * most;
        int other = 0;
        best = 9.0;
        [unroll] for (i = 0; i < 9; ++i) {
            if (near[i] < 0.0 || near[i] >= limit) continue;
            float away = max(abs(off[i].x), abs(off[i].y));
            bool lies = away <= 0.5 && near[i] >= ALIKE * next;
            if ((lies ? away - 1.0 : away) < best) { best = lies ? away - 1.0 : away; other = i; }
        }
        o.behind = best <= 1.0;
        [branch] if (o.behind) o.rest = taken(from[other], off[other]);
    }
    return o;
}

// Which picture something is from: the real one, the one before, the real one of the other eye.
static const uint NOW = 0u, BEFORE = 1u, OTHER = 2u;

// Whether all around `at` is as near as `n`, in texels of that depth.
bool all_alike(Texture2D<float> from, float2 at, float n) {
    float4 d = nearness(from.Gather(smooth, clamp(at, 0.5, render - 0.51) / depth_size));
    return min(min(d.x, d.y), min(d.z, d.w)) >= ALIKE * n && ALIKE * max(max(d.x, d.y), max(d.z, d.w)) <= n;
}

// Nothing of the real picture lies over `uv`. What is beside that goes on there: the nearest of it that
// the picture before or the other eye shows there, or else what is furthest, mirrored at its edge in the
// real one.
float2 beyond(float2 uv, out uint from_which) {
    static const int2 WAYS[8] = { int2(1, 0), int2(-1, 0), int2(0, 1), int2(0, -1), int2(1, 1), int2(-1, 1), int2(1, -1), int2(-1, -1) };
    float2 at = uv * render, then = 0.0, there = 0.0;
    float near = 1e9, away = 1e9, seen = -1.0, seen_there = -1.0;
    int2 from = 0;
    [unroll] for (int k = 0; k < 8; ++k) {
        int2 p;
        int r = 1;
        [loop] for (int i = 0; i < 24; ++i) {
            [branch] if (came(int2(at) + WAYS[k] * r, p)) {
                float n = one(depth, p), far = r * length(float2(WAYS[k]));
                if (n < ALIKE * near || (n * ALIKE < near && far < away)) { near = n; away = far; from = p; }
                float2 was = uv + moves(p) * (1.0 - left);
                [branch] if (n > seen && inside(was)) {
                    was = was * render - before_jitter;
                    if (all_alike(before_depth, was, n)) { seen = n; then = was; }
                }
                // The other eye looks past the edge of what is in front on one of its sides.
                float2 beside = uv - moves(p) * left + float2(apart * n, 0.0);
                [branch] if (apart != 0.0 && n > seen_there && inside(beside)) {
                    beside = beside * render - other_jitter;
                    if (all_alike(other_depth, beside, n)) { seen_there = n; there = beside; }
                }
                break;
            }
            r += 1 + r / 4;
        }
    }
    from_which = NOW;
    if (near > 1e8) return saturate(uv);
    float2 m = moves(from);
    [branch] if (seen < 0.0 && seen_there < 0.0) {
        float2 was = uv + m * (1.0 - left);
        then = was * render - before_jitter;
        if (inside(was) && ALIKE * one(before_depth, int2(floor(then))) <= near) seen = near;
        // What the other eye has there is further than that: then it is a little further aside.
        [branch] if (seen < 0.0 && apart != 0.0) {
            float2 q = uv - m * left;
            float n = one(other_depth, int2(floor((q + float2(apart * near, 0.0)) * render - other_jitter)));
            there = (q + float2(apart * n, 0.0)) * render - other_jitter;
            if (ALIKE * n <= near && inside(q + float2(apart * n, 0.0)) && all_alike(other_depth, there, n)) seen_there = n;
        }
    }
    [branch] if (seen >= 0.0 && seen >= ALIKE * seen_there) {
        from_which = BEFORE;
        return (far_from(before_depth, then) + before_jitter) / render;
    }
    [branch] if (seen_there >= 0.0) {
        from_which = OTHER;
        return (far_from(other_depth, there) + other_jitter) / render;
    }
    // As far behind the edge as this is before it.
    float2 middle = float2(from) + 0.5, e = at - (middle + jitter + m * left * render), mirrored = middle - e;
    bool good = inside(mirrored / render) && ALIKE * one(depth, int2(floor(mirrored))) <= near;
    return (far_from(depth, good ? mirrored : middle) + jitter) / render;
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

// Where what belongs at `uv` is, and in which picture.
struct Found {
    float2 at, rest;
    uint of, rest_of;
    // How much of the pixel is the first.
    float much;
    float3 tint;
};
// Searches from the pixel back to what moves there. At an outline it may find nothing, and bits of what
// is behind stood in the thing before it.
Found search(float2 uv) {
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
    f.at = f.rest = q;
    f.of = f.rest_of = NOW;
    f.much = 1.0;
    f.tint = float3(0.0, 1.0, 0.0);
    [branch] if (best < 0.0) {
        // It has left the picture since, or something has come over it: the picture before still has it.
        bool lost = best <= LOST;
        float2 was = lost ? uv + back.xy * (1.0 - left) : uv + (uv - q) / left * (1.0 - left);
        float most = lost ? lerp(back.z, front.z, 0.5) : -1.3 * best;
        f.of = inside(was) && was_near(was) <= most ? BEFORE : NOW;
        f.at = was;
        f.tint = float3(0.0, 0.0, 1.0);
        // Neither has it.
        [branch] if (f.of == NOW) {
            f.at = saturate(lost ? behind(uv - back.xy * left, most) : q);
            f.tint = float3(1.0, 0.0, 0.0);
        }
    }
    return f;
}

Found find(float2 uv) {
    [branch] if (clean == 0u) return search(uv);
    float4 back = far_tiles.Load(int3(uv * render / (float)TILE, 0));
    Found f;
    f.of = f.rest_of = NOW;
    f.rest = uv;
    f.much = 1.0;
    f.tint = float3(0.0, 1.0, 0.0);
    // Where everything moves alike there is nothing else to find.
    [branch] if (back.w >= UNLIKE) {
        Over o = over(uv);
        f.at = o.at;
        f.rest = o.rest;
        f.much = o.much;
        [branch] if (o.much < 0.98 && !o.behind) {
            f.rest = beyond(uv, f.rest_of);
            f.tint = lerp(f.rest_of == BEFORE ? float3(0.0, 0.0, 1.0) : f.rest_of == OTHER ? float3(1.0, 0.0, 1.0) : float3(1.0, 0.0, 0.0), f.tint, o.much);
        }
        return f;
    }
    [branch] if (follow(uv, surface(uv).xy, f.at) < 0.0) {
        // It has left the picture since: the picture before still has it.
        float2 was = uv + back.xy * (1.0 - left);
        bool old = inside(was);
        f.of = old ? BEFORE : NOW;
        f.at = old ? was : saturate(uv - back.xy * left);
        f.tint = old ? float3(0.0, 0.0, 1.0) : float3(1.0, 0.0, 0.0);
    }
    return f;
}

float4 PS(float4 pos : SV_Position, float2 uv : TEXCOORD0) : SV_Target {
    Found f = find(uv);
    float4 c = 0.0;
    [branch] if (f.much > 0.02) {
        [branch] if (f.of == BEFORE) c = sharp(before, f.at);
        else c = sharp(real, f.at);
    }
    [branch] if (f.much < 0.98) {
        float4 rest;
        [branch] if (f.rest_of == BEFORE) rest = sharp(before, f.rest);
        else if (f.rest_of == OTHER) rest = sharp(other, f.rest);
        else rest = sharp(real, f.rest);
        c = f.much > 0.02 ? lerp(rest, c, f.much) : rest;
    }
    return mark(c, f.tint);
}

// The depth of the same picture. Its texels show their own places in it, without a jitter.
float PS_Depth(float4 pos : SV_Position, float2 uv : TEXCOORD0) : SV_Target {
    Found f = find(uv);
    bool first = f.much >= 0.5;
    uint of = first ? f.of : f.rest_of;
    float2 off = of == BEFORE ? before_jitter : of == OTHER ? other_jitter : jitter;
    int3 p = int3(clamp((first ? f.at : f.rest) * render - off, 0.5, render - 0.5), 0);
    return of == BEFORE ? before_depth.Load(p) : of == OTHER ? other_depth.Load(p) : depth.Load(p);
}
