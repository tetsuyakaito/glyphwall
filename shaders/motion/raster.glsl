#version 430 core
// Shared prelude. The public grid format is top-down; only snapshots are GL-oriented.
layout(location=0) out vec4 color;
layout(location=0) uniform vec2 size;
layout(location=1) uniform vec4 gridA; // cols, atlas cell width, padding, snapshot flag
layout(location=2) uniform vec4 gridB;
layout(location=3) uniform uint seed;
layout(location=4) uniform float time;
layout(location=5) uniform bool reverse;
layout(location=9) uniform bool u_mouse_ripple;
layout(location=10) uniform vec2 u_cursor_pos;
layout(location=11) uniform float u_ripple_energy;
layout(location=12) uniform float u_ripple_radius;
layout(location=13) uniform float u_ripple_strength;
layout(location=14) uniform float u_aspect_ratio;
layout(binding=0) uniform sampler2D cellsA;
layout(binding=1) uniform sampler2D atlasA;
layout(binding=2) uniform sampler2D cellsB;
layout(binding=3) uniform sampler2D atlasB;
const vec3 bg = vec3(.008, .010, .016);

vec2 pixel() { return vec2(gl_FragCoord.x, size.y-gl_FragCoord.y); }
vec2 units(vec2 p, float cols) { return p * vec2(cols, .5*cols) / size.x; }

float hash(ivec2 cell, uint channel) {
    uint h = uint(cell.x)*0xb5297a4du + uint(cell.y)*0x68e31da4u + seed + channel*0x1b56c4e9u;
    h ^= h >> 16;
    h *= 0x7feb352du;
    h ^= h >> 15;
    h *= 0x846ca68bu;
    return float((h ^ (h >> 16)) >> 8) * (1.0 / 16777216.0);
}

// Near neighbors in measured ink order for the bundled font. Space stays blank.
int substitute(int code, ivec2 cell) {
    const int pair[95] = int[95](
        32, 59, 94, 56, 80, 125, 75, 45, 41, 40, 43, 42, 95, 39, 96, 92,
        79, 89, 73, 101, 97, 86, 57, 115, 35, 54, 126, 33, 62, 63, 60, 61,
        87, 71, 77, 106, 72, 98, 119, 65, 68, 50, 105, 38, 118, 66, 81, 48,
        36, 78, 103, 107, 116, 100, 53, 64, 104, 49, 109, 99, 47, 108, 34, 44,
        46, 52, 69, 91, 85, 51, 123, 82, 88, 74, 67, 83, 93, 90, 117, 121,
        113, 112, 124, 55, 84, 110, 76, 70, 122, 111, 120, 102, 114, 37, 58
    );
    return hash(cell, 5u+uint(time*18.0)) < .25 ? pair[code-32] : code;
}

vec4 ink(sampler2D cells, sampler2D atlas, vec4 grid, vec2 p, bool cycle) {
    if (grid.w != 0.0) {
        ivec2 dim = textureSize(cells, 0);
        ivec2 xy = min(ivec2(p * vec2(dim) / size), dim-1);
        return vec4(texelFetch(cells, ivec2(xy.x, dim.y-1-xy.y), 0).rgb, 1.0);
    }
    if (grid.x <= 0.0) return vec4(0.0);
    vec2 coord = units(p, grid.x);
    ivec2 cell = ivec2(coord);
    vec4 value = texelFetch(cells, cell, 0);
    int code = int(value.a);
    if (code <= 32 || code > 126) return vec4(0.0);
    if (cycle) code = substitute(code, cell);
    int id = code-32;
    vec2 slot = vec2(id & 15, id >> 4);
    vec2 glyph = grid.y * vec2(1.0, 2.0);
    vec2 uv = slot * (glyph + 2.0*grid.z) + grid.z + fract(coord) * glyph;
    float a = textureLod(atlas, uv / vec2(textureSize(atlas, 0)), 0).r;
    return vec4(value.rgb, a);
}
vec3 paper(vec4 letter) { return mix(bg, letter.rgb, letter.a); }
vec2 ripplePixel(vec2 p) {
    if (!u_mouse_ripple || u_ripple_energy <= 0.001) return p;
    vec2 uv = p / size;
    vec2 delta = uv - u_cursor_pos;
    delta.x *= u_aspect_ratio;
    float distance = length(delta);
    if (distance >= u_ripple_radius) return p;
    float envelope = 1.0 - smoothstep(u_ripple_radius * 0.72, u_ripple_radius, distance);
    float phase = distance / u_ripple_radius * 12.0 - (1.0 - u_ripple_energy) * 10.0;
    float amount = u_ripple_strength * u_ripple_energy * envelope * sin(phase);
    vec2 direction = delta / max(distance, 0.00001);
    uv -= direction * amount / vec2(u_aspect_ratio, 1.0);
    vec2 edge = vec2(0.5) / size;
    return clamp(uv, edge, vec2(1.0) - edge) * size;
}
vec3 first(vec2 p) { return paper(ink(cellsA, atlasA, gridA, ripplePixel(p), false)); }
vec3 second(vec2 p, bool cycle) { return paper(ink(cellsB, atlasB, gridB, ripplePixel(p), cycle)); }
