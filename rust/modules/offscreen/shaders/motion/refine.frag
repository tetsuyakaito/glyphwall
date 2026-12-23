layout(location=6) uniform float phase;
layout(location=7) uniform float tiles; // zero enables the adjacent blend comparison
layout(location=8) uniform bool horizontal;
void main() {
    vec2 p = pixel();
    float k;
    if (tiles > 0.0) {
        // At canonical densities all four tile edges are complete glyph boundaries
        // in BOTH levels. A short moving band softens the handoff.
        ivec2 cell = ivec2(units(p, tiles));
        vec2 uv = min(vec2(1.0), (vec2(cell)+.5) * vec2(1,2) * size.x / (tiles*size));
        vec2 pos = horizontal ? vec2(reverse ? 1.0-uv.x : uv.x, uv.y) : uv.yx;
        float rank = dot(pos, vec2(.73,.09)) + .18*hash(cell, 16u);
        k = smoothstep(rank-.07, rank+.07, phase*1.14-.07);
    } else {
        k = smoothstep(.37, .63, phase);
    }
    if (k <= 0.0) color = vec4(first(p), 1.0);
    else if (k >= 1.0) color = vec4(second(p, false), 1.0);
    else color = vec4(mix(first(p), second(p,false), k), 1.0);
}
