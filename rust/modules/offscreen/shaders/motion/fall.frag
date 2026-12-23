// One row, indexed by outgoing column. Offsets are in screen heights.
layout(binding=4) uniform sampler1D field;
void main() {
    vec2 p = pixel();
    int count = textureSize(field, 0);
    int x = int(p.x * count / size.x);
    vec4 strand = texelFetch(field, x, 0);
    float offset = strand.x * size.y;
    float oldY = p.y - offset;
    if (oldY >= 0.0) {
        color = vec4(first(vec2(p.x, oldY)), 1.0);
        return;
    }

    // One exposure time per incoming glyph, even across a split in the old grid.
    vec2 cell = floor(units(p, gridB.x))+.5;
    float centerY = min(size.y, cell.y * 2.0*size.x / gridB.x);
    int centerX = min(count-1, int(cell.x * count / gridB.x));
    vec4 front = texelFetch(field, centerX, 0);
    bool cycle = time < 1.25 && centerY <= front.x*size.y && centerY > front.z*size.y;
    vec3 revealed = second(p, cycle);

    // Sparse copies of the old letters lag the main group at a slower velocity.
    // Clip each segment to a tapered band above the departing edge.
    float distance = -oldY / (strand.y*size.y);
    float delayedY = p.y - offset * strand.w;
    if (distance < 1.0 && delayedY >= 0.0) {
        ivec2 id = ivec2(x, int(delayedY * count / (2.0*size.x)));
        float chance = hash(id, 8u);
        if (chance > .20 + .54*distance && hash(ivec2(x,0), 9u) > .12) {
            vec4 trail = ink(cellsA, atlasA, gridA, vec2(p.x, delayedY), false);
            float peak = max(trail.r, max(trail.g, trail.b));
            if (gridA.w != 0.0) trail.a *= smoothstep(.02, .18, peak);
            float lift = chance > .85 ? min(1.6, 1.0/max(.01,peak)) : 1.0;
            revealed = mix(revealed, trail.rgb*lift, trail.a*(1.0-smoothstep(.22,1.0,distance)));
        }
    }
    color = vec4(revealed, 1.0);
}
