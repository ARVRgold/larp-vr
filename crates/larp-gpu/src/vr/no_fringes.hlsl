// PS_GaussianAberrativePrePassWithVignette (43b4c00d725ac9c7) without its fringes: the first pass
// of the blur towards the edges of the view, whose output is the picture from then on. The title
// itself copies the scene where the mask is 0; here that is everywhere.

// The second view of the title's descriptor table, see `BUILT_IN` in shader_replace.rs.
Texture2D<float4> scene : register(t0, space2);
SamplerState s0 : register(s0, space0);

struct PSInput
{
    noperspective float4 pos : SV_Position;
    linear float2 uv : TEXCOORD0;
};

float4 main(PSInput input) : SV_Target0
{
    return scene.SampleLevel(s0, input.uv, 0.0f);
}
