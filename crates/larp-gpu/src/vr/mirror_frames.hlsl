// The mirrors of the player's vehicle in an in-between picture (mirror_frames.rs).
cbuffer Constants : register(b0) {
    float4 at[3];       // each mirror from this eye: right, up, ahead (m) and how far around it
    float4 was[3];      // the same in the real picture before
    float4 turn[3];     // from this camera's directions to those of the one before
    float2 tangents;    // half the picture's width and height at 1 m
    float2 render;      // texels of the depth that are drawn on
    float left;         // how much of the way from the picture before to the real one is left
    float near_z;
    float far_z;
    uint inverted;
    uint marked;        // tints what is shown, to look at
};
Texture2D<float4> real : register(t0);
Texture2D<float> depth : register(t1);
Texture2D<uint2> classes : register(t2);
SamplerState smooth : register(s0);

void VS(uint id : SV_VertexID, out float4 pos : SV_Position, out float2 uv : TEXCOORD0) {
    uv = float2((id << 1) & 2, id & 2);
    pos = float4(uv * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
}

int3 texel(float2 uv) {
    return int3(clamp(uv, 0.0, 0.99999) * render, 0);
}
float3 ray(float2 uv) {
    return float3((uv.x * 2.0 - 1.0) * tangents.x, (1.0 - uv.y * 2.0) * tangents.y, 1.0);
}
float ahead(float2 uv) {
    float d = depth.Load(texel(uv));
    return inverted != 0u ? near_z / max(d, 1e-6) : near_z * far_z / max(far_z - d * (far_z - near_z), 1e-6);
}
// How far what mirror `m` has at `uv` has come since the in-between picture's time.
float2 moved(float2 uv, uint m) {
    float3 p = ray(uv) * clamp(ahead(uv), at[m].z - at[m].w, at[m].z + at[m].w) - at[m].xyz;
    float3 b = float3(dot(turn[0].xyz, p), dot(turn[1].xyz, p), dot(turn[2].xyz, p)) + was[m].xyz;
    float2 before = b.xy / (max(b.z, 0.05) * tangents) * float2(0.5, -0.5) + 0.5;
    return (before - uv) * left;
}

// What is seen in a mirror moves otherwise than its glass, and between two pictures nothing says how.
// So the newest real picture is shown there, moved as the vehicle around it is.
float4 PS(float4 pos : SV_Position, float2 uv : TEXCOORD0) : SV_Target {
    [loop] for (uint m = 0; m < 3; ++m) {
        if (at[m].w <= 0.0) continue;
        float2 q = uv;
        [unroll] for (uint i = 0; i < 3; ++i) q = uv - moved(q, m);
        if (any(q < 0.0) || any(q > 1.0) || (classes.Load(texel(q)).g & 7u) != 2u) continue;
        if (distance(ray(q) * ahead(q), at[m].xyz) < at[m].w)
            return real.SampleLevel(smooth, q, 0.0) + float4(0.0, marked != 0u ? 0.3 : 0.0, 0.0, 0.0);
    }
    discard;
    return 0.0;
}
