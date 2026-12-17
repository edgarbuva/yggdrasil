"use strict";
// Use the same geometry as the screen renderer. DOM construction keeps user
// text separate from markup. Only embedded raster images are allowed as URLs.
class VectorPath {
  d = "";
  moveTo(x, y) {
    this.d += `M${x} ${y}`;
  }
  lineTo(x, y) {
    this.d += `L${x} ${y}`;
  }
  bezierCurveTo(...args) {
    this.d += "C" + args.join(" ");
  }
  quadraticCurveTo(...args) {
    this.d += "Q" + args.join(" ");
  }
  closePath() {
    this.d += "Z";
  }
  rect(x, y, w, h) {
    this.d += `M${x} ${y}h${w}v${h}h${-w}Z`;
  }
  ellipse(x, y, rx, ry) {
    this.moveTo(x - rx, y);
    this.d += `a${rx} ${ry} 0 1 0 ${rx * 2} 0a${rx} ${ry} 0 1 0 ${-rx * 2} 0Z`;
  }
}

function vectorSvg(b) {
  const ns = "http://www.w3.org/2000/svg";
  function node(tag, props, parent) {
    const el = document.createElementNS(ns, tag);
    for (const [key, value] of Object.entries(props))
      el.setAttribute(key, value);
    parent?.append(el);
    return el;
  }
  const svg = node("svg", {
    viewBox: [b.x, b.y, b.w, b.h].join(" "),
    width: b.w,
    height: b.h,
  });
  const defs = node("defs", {}, svg);
  const paint = (color) =>
    /^#[0-9a-f]{3,8}$/i.test(color) ? color : "#224538";
  const measure = document.createElement("canvas").getContext("2d");
  let serial = 0;
  class VectorContext {
    group = node(
      "g",
      { "stroke-linejoin": "round", "stroke-linecap": "round" },
      svg,
    );
    path = new VectorPath();
    save() {}
    restore() {}
    translate(x, y) {
      this.transform(`translate(${x} ${y})`);
    }
    rotate(a) {
      this.transform(`rotate(${(a * 180) / Math.PI})`);
    }
    transform(t) {
      this.group.setAttribute(
        "transform",
        (this.group.getAttribute("transform") || "") + " " + t,
      );
    }
    beginPath() {
      this.path = new VectorPath();
    }
    moveTo(x, y) {
      this.path.moveTo(x, y);
    }
    lineTo(x, y) {
      this.path.lineTo(x, y);
    }
    closePath() {
      this.path.closePath();
    }
    stroke(path = this.path) {
      node(
        "path",
        {
          d: path.d,
          fill: "none",
          stroke: paint(this.strokeStyle),
          "stroke-width": this.lineWidth,
          opacity: this.globalAlpha,
        },
        this.group,
      );
    }
    fill(path = this.path) {
      node(
        "path",
        { d: path.d, fill: paint(this.fillStyle), opacity: this.globalAlpha },
        this.group,
      );
    }
    clip(path = this.path) {
      const id = "mask" + serial++;
      node("path", { d: path.d }, node("clipPath", { id }, defs));
      this.group = node("g", { "clip-path": `url(#${id})` }, this.group);
    }
    drawImage(img, x, y, width, height) {
      if (/^data:image\/(png|webp|gif|jpeg);base64,/.test(img.src))
        node(
          "image",
          {
            href: img.src,
            x,
            y,
            width,
            height,
            preserveAspectRatio: "none",
            opacity: this.globalAlpha,
          },
          this.group,
        );
    }
    fillText(text, x, y, maxWidth) {
      measure.font = this.font;
      const props = {
        x,
        y,
        fill: paint(this.fillStyle),
        opacity: this.globalAlpha,
        "font-size": parseFloat(this.font.match(/[\d.]+px/)?.[0]) || 20,
        "font-family": this.font.split("px ").pop(),
        "font-style": this.font.includes("italic") ? "italic" : "normal",
        "font-weight": this.font.includes("bold") ? "bold" : "normal",
        "text-anchor":
          this.textAlign === "center"
            ? "middle"
            : this.textAlign === "right"
              ? "end"
              : "start",
      };
      if (measure.measureText(text).width > maxWidth)
        Object.assign(props, {
          textLength: maxWidth,
          lengthAdjust: "spacingAndGlyphs",
        });
      node("text", props, this.group).textContent = text;
    }
  }
  for (const key of list())
    render(new VectorContext(), objects[key], VectorPath);
  return new XMLSerializer().serializeToString(svg);
}
