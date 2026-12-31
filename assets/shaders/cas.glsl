// Contrast Adaptive Sharpening (CAS), reimplemented from the published
// AMD FidelityFX CAS algorithm for mpv's user-shader form. Not copied
// from the FidelityFX SDK sources.
//
// Hooks MAIN, so it sharpens the scaled image; appended after an
// upscaling preset it sharpens the upscaled result. The math assumes
// values in [0, 1] (SDR), like the other sharpening shaders here.

//!HOOK MAIN
//!BIND HOOKED
//!DESC Contrast Adaptive Sharpening

// Sharpening strength, 0.0 (least) to 1.0 (most).
#define CAS_STRENGTH 0.5

vec4 hook() {
    // Fetch a 3x3 neighbourhood; only the cross feeds the filter.
    //   a b c
    //   d e f
    //   g h i
    vec4 e = HOOKED_texOff(vec2( 0.0,  0.0));
    vec3 b = HOOKED_texOff(vec2( 0.0, -1.0)).rgb;
    vec3 d = HOOKED_texOff(vec2(-1.0,  0.0)).rgb;
    vec3 f = HOOKED_texOff(vec2( 1.0,  0.0)).rgb;
    vec3 h = HOOKED_texOff(vec2( 0.0,  1.0)).rgb;

    // Soft min and max over the cross and centre.
    vec3 mnRGB = min(min(min(d, e.rgb), f), h);
    mnRGB = min(mnRGB, b);
    vec3 mxRGB = max(max(max(d, e.rgb), f), h);
    mxRGB = max(mxRGB, b);

    // Smooth minimum distance to the signal limit, divided by the
    // smooth maximum: how much sharpening this pixel can take before
    // it would clip. Near-black or near-white areas sharpen less.
    vec3 ampRGB = clamp(min(mnRGB, 2.0 - mxRGB) / max(mxRGB, vec3(1e-5)), 0.0, 1.0);
    ampRGB = sqrt(ampRGB);

    // Filter shape: the peak weight runs from -1/8 (weakest) to
    // -1/5 (strongest) with the strength setting.
    float peak = -1.0 / mix(8.0, 5.0, CAS_STRENGTH);
    vec3 wRGB = ampRGB * peak;

    // Filter: centre plus the weighted cross, renormalised.
    vec3 window = (b + d + f + h) * wRGB + e.rgb;
    vec3 outColor = clamp(window / (1.0 + 4.0 * wRGB), 0.0, 1.0);
    return vec4(outColor, e.a);
}
