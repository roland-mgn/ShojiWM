// Liquid glass over all that is drawn below it. `tex` is that with the blur of the look, and `sharp` the
// same without. Lengths are physical pixels, from the top left of what is drawn here.
//
// Pieces that reach for each other are one body, as the drops of a liquid. Without any (`count` 0) all of
// the node that this is on is one, with its corners and those of what clips it.

const int PIECES = 8;

uniform sampler2D sharp;
uniform float count;
uniform vec4 pieces[PIECES]; // middle, half the size
uniform vec4 shapes[PIECES]; // corners, reach (below 0: in line), ink, opacity
uniform vec4 tints[PIECES];  // colour, how much
uniform vec4 press[PIECES];  // where, how much
uniform vec4 views[PIECES];  // times as big across and down, what stays
uniform vec4 lens;           // bend, edge, split, softness
uniform vec4 light;          // shine, border, shadow, glow
uniform vec4 colour;         // brightness, the least over black, strength, tint
uniform vec4 more;           // frost, grain, wobble, theme
uniform vec4 clip_box;       // left, top, right, bottom
uniform vec2 clip_fade;      // at the top and at the bottom

vec4 g_box;
vec4 g_corners;
vec4 g_clip;
vec4 g_clip_corners;

float g_luma(vec3 c) { return dot(c, vec3(0.2126, 0.7152, 0.0722)); }

float g_blend(float a, float b, float k) {
    if (k < 0.01) { return min(a, b); }
    float h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

vec2 g_half(int i) {
    // Pressed, it swells.
    return pieces[i].zw + more.z * press[i].z;
}

float g_piece(vec2 p, vec2 middle, vec2 half_size, float corner) {
    float r = min(corner, min(half_size.x, half_size.y));
    vec2 q = abs(p - middle) - half_size + r;
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2(0.0))) - r;
}

// A piece that reaches for others joins those before it, up to the last one that doesn't.
float g_field(vec2 p) {
    if (count < 0.5) { return max(shoji_rrect_sdf(p, g_box, g_corners), shoji_rrect_sdf(p, g_clip, g_clip_corners)); }
    float others = 1e5;
    float d = 1e5;
    float cut = -1e5;
    float thick = 0.0;
    for (int i = 0; i < PIECES; i++) {
        if (float(i) >= count) { break; }
        vec2 h = g_half(i);
        if (h.y <= 0.5) { continue; }
        float e = g_piece(p, pieces[i].xy, h, shapes[i].x);
        float reach = shapes[i].y;
        if (reach == 0.0) {
            others = min(others, max(d, cut));
            d = e;
            cut = -1e5;
            thick = h.y;
        } else {
            d = g_blend(d, e, abs(reach));
            thick = max(thick, h.y);
            if (reach < 0.0) { cut = abs(p.y - pieces[i].y) - thick; }
        }
    }
    return min(others, max(d, cut));
}

float g_curl(float t, float width) {
    float x = 1.0 - clamp(t / width, 0.0, 1.0);
    float e = clamp(lens.w / width, 0.0001, 0.5);
    float top = sqrt(1.0 + e);
    return (top - sqrt(max(1.0 - x * x, 0.0) + e)) / (top - sqrt(e));
}

vec3 g_behind(EffectContext effect, vec2 p) {
    vec2 uv = clamp(effect_texture_uv_from_content_phy_px(effect, p), vec2(0.0), vec2(1.0));
    vec3 frosted = texture2D(tex, uv).rgb;
    if (more.x >= 1.0) { return frosted; }
    return mix(texture2D(sharp, uv).rgb, frosted, more.x);
}

float g_noise(vec2 cell) {
    vec3 q = fract(vec3(cell.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

vec4 shader_main(EffectContext effect) {
    vec2 p = effect_content_phy_px(effect);
    float scale = effect.scale;
    g_box = effect.frame_rect_phy_px - vec4(effect.content_rect_phy_px.xy, 0.0, 0.0);
    g_corners = effect.frame_radius_phy_px;
    g_clip = effect.has_clip ? effect.clip_rect_phy_px - vec4(effect.content_rect_phy_px.xy, 0.0, 0.0) : g_box;
    g_clip_corners = effect.has_clip ? effect.clip_radius_phy_px : g_corners;
    float seen = step(clip_box.x, p.x) * step(p.x, clip_box.z) * step(clip_box.y, p.y) * step(p.y, clip_box.w);
    if (clip_fade.x > 0.0) { seen *= smoothstep(clip_box.y, clip_box.y + clip_fade.x, p.y); }
    if (clip_fade.y > 0.0) { seen *= smoothstep(clip_box.w, clip_box.w - clip_fade.y, p.y); }
    if (seen <= 0.0) { return vec4(0.0); }
    float d = g_field(p);
    float far = 24.0 * scale;
    if (d > far + 8.0 * scale) { return vec4(0.0); }

    // What the pieces are like here.
    float thick = 0.0;
    float ink = 0.0;
    float there = 0.0;
    vec4 tint = vec4(0.0);
    vec3 view = vec3(0.0);
    vec2 middle = vec2(0.0);
    float glow = 0.0;
    float sum = 1e-6;
    float wet = 1e-6;
    if (count < 0.5) {
        thick = min(g_box.z, g_box.w) * 0.5;
        ink = shapes[0].z;
        there = shapes[0].w;
        tint = tints[0];
        view = views[0].xyz;
        middle = g_box.xy + g_box.zw * 0.5;
        sum = 1.0;
        wet = 1.0;
    }
    for (int i = 0; i < PIECES; i++) {
        if (float(i) >= count) { break; }
        vec2 h = g_half(i);
        if (h.y <= 0.5) { continue; }
        float e = max(g_piece(p, pieces[i].xy, h, shapes[i].x), 0.0) / scale;
        float w = exp(-e / 6.0);
        thick += min(min(h.x, h.y), shapes[i].x) * w;
        ink += shapes[i].z * w;
        there += shapes[i].w * w;
        view += views[i].xyz * w;
        middle += pieces[i].xy * w;
        sum += w;
        // Colours meet in a neck, but stay out of the next piece.
        float close = exp(-e / 1.6);
        tint += tints[i] * close;
        wet += close;
        float from_press = length(p - press[i].xy) / scale;
        glow += clamp(press[i].z, 0.0, 1.0) * exp(-from_press * from_press / 900.0) * close;
    }
    thick /= sum; ink /= sum; there /= sum; view /= sum; middle /= sum;
    tint /= wet; glow /= wet;
    seen *= there;

    // A soft shadow, and a thin dark line around it.
    float line = max(0.5 * scale, 0.5);
    float shade = 0.0;
    if (light.z > 0.0 && d > -scale) {
        float e = g_field(p - vec2(0.0, 6.0 * scale));
        shade = light.z * mix(0.4, 1.0, ink) * pow(smoothstep(far, -8.0 * scale, e), 1.7);
    }
    float outside = clamp(line - d + 0.5, 0.0, 1.0);
    shade = 1.0 - (1.0 - shade) * (1.0 - outside * light.y * mix(0.07, 0.30, ink));
    if (d > line + 0.5) { return vec4(0.0, 0.0, 0.0, shade * seen); }

    float t = max(-d, 0.0);
    float edge = clamp(thick, 1.0, lens.y);
    float thin = edge / lens.y;
    float h = max(0.8 * scale, edge * 0.2);
    vec2 g = vec2(g_field(p + vec2(h, 0.0)) - g_field(p - vec2(h, 0.0)),
                  g_field(p + vec2(0.0, h)) - g_field(p - vec2(0.0, h))) / (2.0 * h);
    float steep = length(g);
    vec2 inward = -g / max(steep, 1e-4);
    // Opposing sides cancel at a neck: ease off there instead of flipping over.
    float coherence = smoothstep(0.15, 0.85, steep);
    float bend = g_curl(t, edge) * coherence;
    float reach = lens.x * min(170.0 * scale, thick * 2.3) * thin;
    // Things in it may look bigger or smaller.
    vec2 q = p - middle;
    float still = view.z;
    float y = abs(q.y);
    y = y > still ? still + (y - still) / max(view.y, 0.1) : y;
    q = middle + vec2(q.x / max(view.x, 0.1), sign(q.y) * y);
    // Over a line of words only its two ends bend, so that what they are on keeps its edges.
    vec2 way = still > 0.0 ? vec2(inward.x * abs(inward.x), 0.0) : inward;
    vec2 at = q + way * bend * reach;
    vec2 fringe = way * coherence * g_curl(t, max(edge * 0.5, 1.0)) * lens.z * thin;
    vec3 c = g_behind(effect, at);
    if (lens.z > 0.01) {
        c.r = g_behind(effect, at - fringe).r;
        c.b = g_behind(effect, at + fringe).b;
    }

    // Its colour is that of what is behind it, stronger and brighter. Over black there is a least.
    float own = g_luma(c);
    c = max(mix(vec3(own), c, colour.z), vec3(0.0));
    vec3 dark = c * (1.0 + colour.x) + colour.y * (1.0 - smoothstep(0.0, 0.3, own));
    vec3 pale = 1.0 - (1.0 - c) * (1.0 - clamp(0.45 + colour.x, 0.0, 1.0));
    // What is written on it has to be read. It gets darker or paler for that, in its own colour.
    dark *= 1.0 - 0.55 * smoothstep(0.30, 0.85, g_luma(dark));
    pale = 1.0 - (1.0 - pale) * (1.0 - 0.6 * smoothstep(0.75, 0.35, g_luma(pale)));
    c = mix(pale, dark, ink);
    c = mix(c, mix(vec3(0.98), vec3(0.045), ink), more.w);
    c = mix(c, tint.rgb, tint.a * colour.w);

    // Light comes from the upper left, and out again at the other side.
    float lit = dot(-inward, normalize(vec2(-0.45, -0.89)));
    float glint = 0.12 + 0.88 * pow(max(lit, 0.0), 1.5) + 0.5 * pow(max(-lit, 0.0), 1.5);
    float shine = clamp(light.x * glint * coherence * (1.2 * exp(-t / (2.0 * scale)) + 0.3 * bend), 0.0, 1.0);
    c = 1.0 - (1.0 - clamp(c, 0.0, 1.0)) * (1.0 - shine * vec3(0.94, 0.97, 1.0));
    // And from where it is pressed, in the colour that is there.
    c += (c * 0.7 + 0.10) * glow * light.w;
    float inside = clamp(line + d + 0.5, 0.0, 1.0);
    c = mix(c, vec3(1.0), inside * (0.45 + 0.55 * abs(lit)) * coherence * light.y * mix(0.60, 0.24, ink));
    if (more.y > 0.0) {
        float n = g_noise(floor(p)) + g_noise(floor(p) + 71.7) - 1.0;
        c = mix(c, vec3(step(0.0, n)), abs(n) * more.y * 0.26);
    }

    float cover = clamp(0.5 - d, 0.0, 1.0);
    return vec4(clamp(c, 0.0, 1.0) * cover, cover + (1.0 - cover) * shade) * seen;
}
