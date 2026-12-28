void main() {
    vec2 p = pixel();
    ivec2 cell = ivec2(units(p, gridB.x));
    if (reverse) cell.x = int(gridB.x)-1-cell.x;
    float x = (cell.x+.5)/gridB.x;
    // Neighboring rows often move together. A few cells lag behind the front.
    float delay = .09*hash(ivec2(0,cell.y/3), 11u) + .12*hash(ivec2(0,cell.y), 12u);
    float tooth = (hash(cell, 13u)-.5)*min(.055, 3.5/gridB.x);
    if (hash(cell, 14u) > .94) tooth += min(.06, 4.0/gridB.x);
    float age = time - (.03 + delay + .89*x + tooth);
    // Select the glyph before compositing so both sides use the same
    // background blend as a still frame, including on Mesa D3D12.
    vec4 letter = age < 0.0
        ? ink(cellsA, atlasA, gridA, p, false)
        : ink(cellsB, atlasB, gridB, p, age < .105);
    color = vec4(paper(letter), 1.0);
}
