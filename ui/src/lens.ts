/** Draws a sample scene through each lens, so the lens picker can show what each one does. */
export const VIEW: Record<string, [fov: number, fish: number, roll: number, stretch: number]> = {
  Wide: [118, 1, .05, 1], SuperView: [128, 1, .05, 1.1], HyperView: [142, 1, .05, 1.22], Linear: [92, 0, .05, 1], Narrow: [66, 0, .05, 1],
  'Linear, leveled': [88, 0, 0, 1], 'Linear, locked': [76, 0, 0, 1], 'Max SuperView': [150, 1, .05, 1.1], 'Max HyperView': [160, 1, .05, 1.22],
};
export const hasPicture = (lens: string) => lens in VIEW;
export const SCENE = `precision highp float;uniform vec2 R;uniform float T,fov,fish,roll,sx;
float h(vec2 p){p=fract(p*vec2(123.34,345.45));p+=dot(p,p+34.345);return fract(p.x*p.y);}
float n(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(h(i),h(i+vec2(1,0)),f.x),mix(h(i+vec2(0,1)),h(i+vec2(1,1)),f.x),f.y);}
float fbm(vec2 p){float a=.5,s=0.;for(int i=0;i<5;i++){s+=a*n(p);p=p*2.03+7.1;a*=.5;}return s;}
const vec3 S=vec3(.36,.115,.926);
vec3 env(vec3 d){float e=max(d.y,0.);
 vec3 c=mix(vec3(1.,.66,.42),vec3(.56,.62,.70),smoothstep(0.,.26,e));c=mix(c,vec3(.13,.29,.50),smoothstep(.16,.85,e));
 float s=max(dot(d,normalize(S)),0.);c+=vec3(1.,.5,.2)*pow(s,14.)*.55+vec3(1.,.8,.5)*pow(s,1400.)*7.;
 float cl=smoothstep(.5,.85,fbm(d.xz/(e+.16)*vec2(.7,1.7)+3.));c=mix(c,vec3(1.,.74,.60)+pow(s,8.)*.4,cl*.6*smoothstep(.02,.2,e));
 float a=atan(d.x,d.z);
 for(int i=0;i<3;i++){float k=float(i);float m=(.21-k*.062)*fbm(vec2(a*(2.2+k*1.3)+k*9.+1.5,k*4.))*1.35+.012*fbm(vec2(a*26.,k))-.012*k;
  vec3 mc=mix(vec3(.60,.47,.48),vec3(.08,.16,.19),k*.5);mc*=.78+.5*fbm(vec2(a*34.+d.y*30.,d.y*70.-a*12.));mc=mix(mc,vec3(1.,.62,.4),pow(s,10.)*.45*(1.-k*.3)+.10*exp(-e*20.));
  c=mix(c,mc,smoothstep(0.,.0025,m-e));}
 return c;}
void main(){vec2 p=(gl_FragCoord.xy-.5*R)/(.5*max(R.x,R.y));p.x/=sx;float vg=dot(p,p);
 float ro=roll*(1.+.35*sin(T*.7));float cr=cos(ro),sr=sin(ro);p=mat2(cr,-sr,sr,cr)*p;
 float r=length(p)+1e-5,m=radians(fov*.5),th=mix(atan(r*tan(m)),r*m,fish);vec3 d=vec3(p/r*sin(th),cos(th));
 float pt=-.20+.012*sin(T*.9);d.yz=mat2(cos(pt),-sin(pt),sin(pt),cos(pt))*d.yz;
 vec3 c;
 if(d.y>=0.)c=env(d);else{float t=min(-1./d.y,400.);vec2 q=d.xz*t+vec2(0.,T*1.1);float f=1./(1.+t*.10);vec2 g=vec2(0.);float w=1.3,am=.13;
  for(int i=0;i<4;i++){vec2 u=q*w+vec2(T*.35,-T*.2)*float(i+1);float b=n(u);g+=vec2(n(u+vec2(.12,0))-b,n(u+vec2(0,.12))-b)/.12*am;w*=2.1;am*=.62;}
  vec3 N=normalize(vec3(-g.x*f,1.,-g.y*f));vec3 rr=reflect(d,N);rr.y=abs(rr.y)+.004;float fr=.05+.95*pow(1.-max(dot(-d,N),0.),4.);
  c=mix(vec3(.02,.13,.17),env(normalize(rr)),fr);c=mix(c,vec3(.93,.62,.45),smoothstep(60.,400.,t)*.35);
  float kt=-.46/d.y;vec2 k=d.xz*kt;float z=k.y/2.15,hw=.36*sqrt(max(0.,1.-z*z*z));float x=abs(k.x)/max(hw,.001);
  if(k.y>.12&&z<1.){float ed=smoothstep(1.,.965,x);vec3 kc=vec3(.96,.61,.07)*(1.02-.55*x*x);kc+=vec3(1.,.7,.4)*pow(max(0.,1.-abs(k.x-.05)*7.),3.)*.22;
   float ht=length(vec2(k.x,(k.y-1.02)*.72));kc=mix(kc,vec3(.05,.06,.07)+.12*smoothstep(.10,.14,ht),smoothstep(.155,.148,ht));
   float ln=min(abs(k.x-(k.y-1.45)*.62),abs(k.x+(k.y-1.45)*.62));if(abs(k.y-1.45)<.20)kc=mix(kc,vec3(.06),smoothstep(.012,.006,ln));
   kc=mix(kc,vec3(.10,.11,.12),smoothstep(.88,.91,x));c=mix(c,kc,ed);}
 }
 c=1.-exp(-c*1.55);c=pow(c,vec3(1.06));c*=1.-.20*vg*vg;gl_FragColor=vec4(c,1.);}`;
let gl: WebGLRenderingContext | null | undefined, prog: WebGLProgram;
function setup() {
  gl = document.createElement('canvas').getContext('webgl', { preserveDrawingBuffer: true });
  if (!gl) return;
  const add = (type: number, src: string) => { const s = gl!.createShader(type)!; gl!.shaderSource(s, src); gl!.compileShader(s); gl!.attachShader(prog, s); };
  prog = gl.createProgram()!;
  add(gl.VERTEX_SHADER, 'attribute vec2 a;void main(){gl_Position=vec4(a,0,1);}');
  add(gl.FRAGMENT_SHADER, SCENE);
  gl.linkProgram(prog);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) { gl = null; return; }
  gl.useProgram(prog);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  const a = gl.getAttribLocation(prog, 'a');
  gl.enableVertexAttribArray(a);
  gl.vertexAttribPointer(a, 2, gl.FLOAT, false, 0, 0);
}
export function drawLens(to: HTMLCanvasElement, lens: string) {
  if (gl === undefined) setup();
  const v = VIEW[lens], w = (to.width = 320), h = (to.height = 180);
  if (!gl || !v) return;
  gl.canvas.width = w; gl.canvas.height = h;
  gl.viewport(0, 0, w, h);
  const u = (n: string) => gl!.getUniformLocation(prog, n);
  gl.uniform2f(u('R'), w, h);
  [['T', 2], ['fov', v[0]], ['fish', v[1]], ['roll', v[2]], ['sx', v[3]]].forEach(([n, x]) => gl!.uniform1f(u(n as string), x as number));
  gl.drawArrays(gl.TRIANGLES, 0, 3);
  to.getContext('2d')!.drawImage(gl.canvas, 0, 0);
}
