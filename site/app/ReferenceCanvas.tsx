"use client";

import { useEffect, useRef } from "react";

const VERT = `#version 300 es
precision highp float;
in vec4 a_seed;
uniform float u_time;
uniform vec2 u_mouse;
uniform float u_dpr;
out float v_alpha;
out float v_red;
out float v_flash;

void main() {
  float t = u_time * 0.09;
  float a = t + a_seed.z * 1.8;
  float c = cos(a);
  float s = sin(a);
  vec3 p = vec3(a_seed.x * c - a_seed.y * s, a_seed.x * s + a_seed.y * c, a_seed.z);
  float tx = 0.48;
  float cx = cos(tx);
  float sx = sin(tx);
  p = vec3(p.x, p.y * cx - p.z * sx, p.y * sx + p.z * cx);
  float z = p.z + 3.2;
  vec2 pos = p.xy * (2.6 / z);
  vec2 d = pos - u_mouse;
  float md = length(d);
  float push = smoothstep(0.55, 0.0, md);
  pos += (d / (md + 0.001)) * push * 0.12;
  pos.y += 0.02;
  gl_Position = vec4(pos.x, pos.y, 0.0, 1.0);
  float size = (1.0 + 0.7 * a_seed.w) * (2.5 / z);
  gl_PointSize = max(1.0, size * u_dpr * 2.0);
  v_alpha = clamp(0.3 + 0.7 * (1.0 - (z - 2.1) / 2.2), 0.12, 1.0);
  v_red = step(0.9, a_seed.w);
  v_flash = 0.78 + 0.22 * sin(u_time * (0.8 + a_seed.w * 2.0) + a_seed.z * 7.0);
}`;

const FRAG = `#version 300 es
precision highp float;
in float v_alpha;
in float v_red;
in float v_flash;
out vec4 outColor;

void main() {
  vec2 c = gl_PointCoord - vec2(0.5);
  float d = length(c);
  if (d > 0.5) discard;
  float core = smoothstep(0.5, 0.05, d);
  vec3 ink = vec3(0.88, 0.86, 0.82);
  vec3 red = vec3(1.0, 0.09, 0.22);
  vec3 col = mix(ink, red, v_red) * v_flash;
  outColor = vec4(col, core * v_alpha * (0.28 + 0.42 * v_red));
}`;

function shader(gl: WebGL2RenderingContext, type: number, src: string) {
  const s = gl.createShader(type);
  if (!s) return null;
  gl.shaderSource(s, src);
  gl.compileShader(s);
  if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) {
    gl.deleteShader(s);
    return null;
  }
  return s;
}

export default function ReferenceCanvas() {
  const ref = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const gl = canvas.getContext("webgl2", {
      alpha: true,
      antialias: true,
      premultipliedAlpha: false,
    });
    if (!gl) return;

    const vs = shader(gl, gl.VERTEX_SHADER, VERT);
    const fs = shader(gl, gl.FRAGMENT_SHADER, FRAG);
    if (!vs || !fs) return;
    const program = gl.createProgram();
    if (!program) return;
    gl.attachShader(program, vs);
    gl.attachShader(program, fs);
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return;
    gl.useProgram(program);

    const count = 3600;
    const data = new Float32Array(count * 4);
    let s = 1337;
    const rand = () => {
      s = (s * 16807) % 2147483647;
      return (s - 1) / 2147483646;
    };
    for (let i = 0; i < count; i += 1) {
      const radius = Math.sqrt(rand()) * 1.15;
      const angle = rand() * Math.PI * 2;
      data[i * 4] = Math.cos(angle) * radius;
      data[i * 4 + 1] = Math.sin(angle) * radius * 0.72;
      data[i * 4 + 2] = (rand() - 0.5) * 1.1;
      data[i * 4 + 3] = rand();
    }

    const vao = gl.createVertexArray();
    const buffer = gl.createBuffer();
    if (!vao || !buffer) return;
    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
    const loc = gl.getAttribLocation(program, "a_seed");
    gl.enableVertexAttribArray(loc);
    gl.vertexAttribPointer(loc, 4, gl.FLOAT, false, 0, 0);

    const uTime = gl.getUniformLocation(program, "u_time");
    const uMouse = gl.getUniformLocation(program, "u_mouse");
    const uDpr = gl.getUniformLocation(program, "u_dpr");
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.SRC_ALPHA, gl.ONE);
    gl.clearColor(0, 0, 0, 0);

    const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const started = performance.now();
    let raf = 0;
    let visible = true;
    let mouseX = 0;
    let mouseY = 0;

    const render = (now: number) => {
      const rect = canvas.getBoundingClientRect();
      const w = Math.max(1, Math.round(rect.width * Math.min(window.devicePixelRatio || 1, 2)));
      const h = Math.max(1, Math.round(rect.height * Math.min(window.devicePixelRatio || 1, 2)));
      if (canvas.width !== w || canvas.height !== h) {
        canvas.width = w;
        canvas.height = h;
      }
      gl.viewport(0, 0, w, h);
      gl.clear(gl.COLOR_BUFFER_BIT);
      gl.useProgram(program);
      gl.bindVertexArray(vao);
      gl.uniform1f(uTime, reduce ? 0 : (now - started) / 1000);
      gl.uniform2f(uMouse, mouseX, mouseY);
      gl.uniform1f(uDpr, Math.min(window.devicePixelRatio || 1, 2));
      gl.drawArrays(gl.POINTS, 0, count);
      raf = 0;
      if (!reduce && visible) raf = requestAnimationFrame(render);
    };

    const onMove = (event: PointerEvent) => {
      const rect = canvas.getBoundingClientRect();
      if (rect.width === 0 || rect.height === 0) return;
      mouseX = ((event.clientX - rect.left) / rect.width) * 2 - 1;
      mouseY = 1 - ((event.clientY - rect.top) / rect.height) * 2;
      if (reduce && raf === 0) render(performance.now());
    };

    const observer = new ResizeObserver(() => {
      if (raf === 0) render(performance.now());
    });
    observer.observe(canvas);
    const intersection = new IntersectionObserver((entries) => {
      visible = entries[0]?.isIntersecting ?? true;
      if (visible && !reduce && raf === 0) raf = requestAnimationFrame(render);
    });
    intersection.observe(canvas);
    window.addEventListener("pointermove", onMove, { passive: true });
    raf = requestAnimationFrame(render);

    return () => {
      if (raf) cancelAnimationFrame(raf);
      window.removeEventListener("pointermove", onMove);
      observer.disconnect();
      intersection.disconnect();
      gl.deleteBuffer(buffer);
      gl.deleteVertexArray(vao);
      gl.deleteProgram(program);
    };
  }, []);

  return <canvas ref={ref} className="hero-gl" aria-hidden="true" />;
}
