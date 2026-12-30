// Detailed vitals: HP, oxygen, food and water as life-support canisters, organ holograms or a view
// under the microscope. Drawn on the graphics card (WebGL 2) by the code below; every shape is
// built from maths, there are no picture files.
//
// Kept light for the game running next to it: only the picked style is compiled, all gauges share
// one small drawing surface, nothing is drawn more than FPS times a second, and nothing at all while
// a gauge is out of sight, there are no vitals, or Animations is Off (then: one still picture).
// "Light" doesn't use the 3D part at all. It also stands in without a real graphics card, and while
// a 3D style is being prepared.
// The card styles are another picture (bodycards.js) in the Vitals panel; the small gauges of Pilot vitals are
// then the flat ones, standing still ("scanlive": moving).
import { DESIGNS, isDesign } from "./bodycards.js";

const TAU = Math.PI * 2;
export const STYLES = [["canister", "Life-support canisters"], ["organ", "Organ holograms"], ["micro", "Under the microscope"], ["light", "Neon rings (light, for low-end PCs)"], ["scanlive", "Cards, compact"], ["scan", "Cards, compact, always still"], ...DESIGNS.filter(([k]) => k !== "scan")];
/** Cards with everything about your body and the air around you, instead of four gauges. */
export const isCards = (style) => style === "scanlive" || isDesign(style);
export const FPS = 30;
const MAX_PX = 420; // longest side of one gauge in real pixels

const HEAD = `#version 300 es
precision highp float;
uniform vec2 R; uniform float T, P, B, A, BP; uniform int K; uniform vec3 C, S; out vec4 O;
float h1(vec3 p){ p=fract(p*vec3(.1031,.1130,.0973)); p+=dot(p,p.yzx+31.7); return fract((p.x+p.y)*p.z); }
vec3 h3(vec3 p){ return vec3(h1(p+1.7),h1(p+19.3),h1(p+47.1)); }
float vn(vec3 p){ vec3 i=floor(p),f=fract(p); f=f*f*(3.-2.*f); return mix(mix(mix(h1(i),h1(i+vec3(1,0,0)),f.x),mix(h1(i+vec3(0,1,0)),h1(i+vec3(1,1,0)),f.x),f.y),mix(mix(h1(i+vec3(0,0,1)),h1(i+vec3(1,0,1)),f.x),mix(h1(i+vec3(0,1,1)),h1(i+vec3(1,1,1)),f.x),f.y),f.z); }
float fbm(vec3 p){ return .55*vn(p)+.28*vn(p*2.1+3.)+.17*vn(p*4.3+7.); }
mat2 rot(float a){ float c=cos(a),s=sin(a); return mat2(c,-s,s,c); }
float smin(float a,float b,float k){ float h=max(k-abs(a-b),0.)/k; return min(a,b)-h*h*k*.25; }
float smax(float a,float b,float k){ return -smin(-a,-b,k); }
float cap(vec3 p,vec3 a,vec3 b,float r1,float r2){ vec3 q=p-a,d=b-a; float h=clamp(dot(q,d)/dot(d,d),0.,1.); return length(q-d*h)-mix(r1,r2,h); }
// A dark studio with two long lamps and a coloured glow: what metal and glass reflect.
vec3 env(vec3 d,vec3 c){ float k=smoothstep(.55,.95,dot(d,normalize(vec3(-.7,.45,-.5)))); float w=smoothstep(.93,.985,dot(d,normalize(vec3(.85,.15,-.35)))); return vec3(.02,.035,.055)+vec3(.75,.9,1.)*k*.8+vec3(.6,.8,1.)*w*1.3+c*.25*smoothstep(.2,-.9,d.y)+vec3(.05,.08,.12)*smoothstep(-.1,.8,d.y); }
const mat3 TM=mat3(.7374,-.5403,.4056,.6313,.7628,-.1319,-.2380,.3553,.9010);
// Glow fades out before the edge of the picture, so it never ends in a straight line.
float rim(){ vec2 e=min(gl_FragCoord.xy,R-gl_FragCoord.xy)/min(R.x,R.y); return smoothstep(0.,.11,min(e.x,e.y)); }
vec3 tone(vec3 c){ c=max(c,0.); return pow(1.-exp(-c*1.35),vec3(.88)); }
`;
// ---- Look A: life-support canisters ------------------------------------------------------------
const CANISTER = HEAD + `
const float GR=.63;
float wave(vec2 q){ float a=.018; float w=a*sin(q.x*7.+T*2.1)+a*.7*sin(q.y*9.-T*1.7+q.x*4.)+a*.5*sin((q.x+q.y)*13.+T*3.1); if(K==3){ float t=mod(T,3.4)-.55, r=length(q); if(t>0.) w+=.05*sin(r*26.-t*13.)*exp(-t*1.6)*exp(-abs(r-t*.5)*5.);} return w; }
float level(){ return mix(-.76,.7,P); }
float solid(vec3 p){
float r=length(p.xz), y=p.y, ay=abs(y), an=atan(p.z,p.x);
vec2 q=abs(vec2(r-.40,ay-.965))-vec2(.40,.115); float d=length(max(q,0.))+min(max(q.x,q.y),0.)-.03;
d=max(d,-(length(vec2(r-.845,ay-.99))-.028));                                   // groove round each cap
q=abs(vec2(r-.665,ay-.80))-vec2(.055,.045); d=min(d,length(max(q,0.))+min(max(q.x,q.y),0.)-.012); // collar
float n=12., s=TAU_/n, a=mod(an+s*.5,s)-s*.5; vec3 b=vec3(r*cos(a),ay,r*sin(a));
d=min(d,max(length(b.yz-vec2(.915,0.))-.036,abs(b.x-.835)-.03));                   // bolts
n=4.; s=TAU_/n; a=mod(an+.62+s*.5,s)-s*.5; b=vec3(r*cos(a),y,r*sin(a)); d=min(d,max(length(b.xz-vec2(.765,0.))-.028,abs(y)-.9)); // rods
d=min(d,max(r-.2,abs(y-1.13)-.06)); d=min(d,length(vec2(r-.2,y-1.17))-.03);        // valve on top
return d;
}
void main(){
vec2 p=(gl_FragCoord.xy*2.-R)/min(R.y,R.x*1.22)*1.34; p.y-=.0;
float ta=.21; vec3 rd=vec3(0.,-sin(ta),cos(ta)), up=vec3(0.,cos(ta),sin(ta)); vec3 ro=vec3(p.x,0,0)+up*p.y-rd*3.;
vec3 col=vec3(0); float al=0.;
// metal, front part
float t=1.6; bool hit=false; for(int i=0;i<70;i++){ float d=solid(ro+rd*t); if(d<.0015){hit=true;break;} t+=d*.8; if(t>4.6)break; }
float tm=hit?t:99.; vec3 metal=vec3(0);
if(hit){ vec3 q=ro+rd*t; vec2 e=vec2(.002,0); vec3 n=normalize(vec3(solid(q+e.xyy)-solid(q-e.xyy),solid(q+e.yxy)-solid(q-e.yxy),solid(q+e.yyx)-solid(q-e.yyx)));
  float br=.75+.5*vn(vec3(atan(q.z,q.x)*3.,q.y*120.,1.)); vec3 rf=reflect(rd,n); float f=.35+.65*pow(1.-abs(dot(n,rd)),3.);
  metal=vec3(.075,.095,.125)*(.35+.9*max(0.,dot(n,normalize(vec3(-.6,.6,-.6)))))*br+env(rf,S)*vec3(.62,.72,.82)*f*br;
  float ay=abs(q.y), r=length(q.xz); float led=smoothstep(.02,.006,abs(ay-.99))*step(.8,r)*step(r,.835); metal+=S*led*(1.3+1.1*B); metal+=S*.22*smoothstep(.2,0.,abs(ay-.86))*step(r,.8);
  float oc=clamp(solid(q+n*.09)/.09,0.,1.); metal*=.45+.55*oc; }
// the glass tube
float a=dot(rd.xz,rd.xz), b=dot(ro.xz,rd.xz), c=dot(ro.xz,ro.xz)-GR*GR, D=b*b-a*c;
if(D>0.){ D=sqrt(D); float t0=(-b-D)/a,t1=(-b+D)/a; vec3 g=ro+rd*t0; float ty=(.79-ro.y)/rd.y, by=(-.79-ro.y)/rd.y; t0=max(t0,ty); t1=min(t1,by); 
  if(t1>t0 && tm>t0){ float te=min(t1,tm); vec3 acc=vec3(0); float tr=1.; const int N=44; float dt=(te-t0)/float(N); float L=level(); vec3 last=vec3(99); float prev=1.; vec3 deep=C*C*.55;
    float jit=h1(vec3(gl_FragCoord.xy,1.))*.9;
    for(int i=0;i<N;i++){ vec3 q=ro+rd*(t0+(float(i)+jit)*dt); float s=q.y-(L+wave(q.xz)); 
      if(s<0.){ if(prev>0.&&i>0){ vec2 e=vec2(.02,0); vec3 n=normalize(vec3(wave(q.xz-e.xy)-wave(q.xz+e.xy),.04,wave(q.xz-e.yx)-wave(q.xz+e.yx))); vec3 rf=reflect(rd,n); acc+=tr*(env(rf,C)*.55+C*(.55+.5*pow(max(0.,dot(rf,normalize(vec3(-.4,.7,.5)))),8.))+vec3(.5)*pow(max(0.,n.x*2.+n.z*2.),2.)); tr*=.62; }
        float edge=exp(s*9.), r=length(q.xz), fog=.0;
        if(K==0){ fog=.7+.7*fbm(q*4.+vec3(0,-T*.35,0)); acc+=tr*dt*C*(.55+1.8*B*exp(-r*3.))*fog; }
        else if(K==1){ vec3 w=q; w.xz=w.xz*rot(q.y*2.5+T*.7); fog=pow(fbm(w*3.6+vec3(0,-T*.7,0)),2.)*2.6; acc+=tr*dt*C*(.32+1.5*fog*(.7+.6*A)); }
        else if(K==2){ fog=.6+.8*fbm(q*3.+vec3(T*.08,T*.05,0)); acc+=tr*dt*mix(C,vec3(.95,.8,.35),.35*fog)*fog*.85; }
        else { vec3 w=q*7.+vec3(0,T*.5,0); float ca=abs(sin(w.x+sin(w.z+T))+sin(w.z*1.2+sin(w.x*1.1-T*1.2))); fog=exp(-ca*3.2)*smoothstep(-1.4,.2,s); acc+=tr*dt*C*(.42+2.6*fog); }
        acc+=tr*dt*C*edge*1.4; tr*=exp(-dt*(K==2?1.15:K==1?.35:.7));
        // small solid things: every cell of space holds at most one ball
        float cs=K==2?.23:K==1?.2:.27; vec3 dr=vec3(K==1?.015*sin(T*3.):0.,K==1?T*.32:K==2?-T*.025:T*.16,0.), m=TM*(q-dr); vec3 id=floor(m/cs);
        if(any(notEqual(id,last))){ last=id; vec3 h=h3(id); float den=K==2?.9:K==1?.62:.3; if(K!=0&&h1(id+5.)<den){ float rr=cs*mix(.1,K==2?.30:.27,h.z); vec3 ce=((id+.5+(h-.5)*(1.-2.*rr/cs)*.95)*cs)*TM+dr; vec3 o=ce-ro; float tc=dot(o,rd); vec3 v=o-rd*tc; float dd=dot(v,v);
           if(dd<rr*rr && length(ce.xz)<GR-rr-.02 && ce.y<L-rr*.6 && ce.y>-.76+rr && tc<te){ vec3 hp=ro+rd*(tc-sqrt(rr*rr-dd)); vec3 n=(hp-ce)/rr; float ri=pow(1.-abs(dot(n,rd)),2.2), sp=pow(max(0.,dot(reflect(rd,n),normalize(vec3(-.55,.65,-.5)))),24.);
             if(K==2){ vec3 base=mix(vec3(.95,.62,.2),mix(vec3(.55,.8,.25),vec3(.9,.35,.2),step(.75,h.y)),step(.45,h.y)); float pt=.75+.45*vn(n*3.+id); acc+=tr*(base*pt*(.12+.75*max(0.,dot(n,normalize(vec3(-.5,.7,-.5)))))+ri*C*.35+sp*.5); tr*=.14; }
             else { acc+=tr*(mix(C,vec3(1),.5)*ri*.85+sp*1.3+C*.06); tr*=.86; } } } }
      } else { acc+=tr*dt*C*.035; }
      if(K==0){ float an=atan(q.z,q.x), r=length(q.xz), lit=s<0.?1.:.13; for(int j=0;j<2;j++){ float ph=q.y*5.2-T*.8+float(j)*3.14159; vec3 e=vec3(.3*cos(ph),q.y,.3*sin(ph)); float d=length(q-e); float pul=exp(-pow(fract(q.y*.5+.5-BP)-.5,2.)*30.); acc+=tr*dt*lit*(mix(C,vec3(1.,.75,.8),.35)*exp(-d*d*620.)*(20.+34.*pul)); }
        float ry=(floor(q.y/.115)+.5)*.115, ph=ry*5.2-T*.8; vec2 dir=vec2(cos(ph),sin(ph)); float al2=dot(q.xz,dir), dp=length(vec2(length(q.xz-dir*al2),q.y-ry)); if(abs(al2)<.3) acc+=tr*dt*lit*mix(vec3(1.,.8,.75),C,step(0.,al2)*.7)*exp(-dp*dp*1900.)*13.; }
      prev=s; }
    if(K==3){ float k=mod(T,3.4); if(k<.55){ vec3 ce=vec3(0,mix(.74,L,pow(k/.55,2.)),0); vec3 o=ce-ro; float tc=dot(o,rd); float dd=length((o-rd*tc)*vec3(1.,.7,1.)); acc+=vec3(.7,.9,1.)*smoothstep(.045,.02,dd)*1.2; } }
    // glass: rim, long reflections, etched scale
    vec3 n=normalize(vec3(g.x,0,g.z)); float ri=pow(1.-abs(dot(n,normalize(vec3(0,0,1)))),2.5); vec3 rf=reflect(rd,n); vec3 gl=env(rf,C)*(.10+.65*ri)+vec3(.8,.95,1.)*(smoothstep(.035,.0,abs(n.x+.62))*.3+smoothstep(.012,.0,abs(n.x+.50))*.22+smoothstep(.02,.0,abs(n.x-.8))*.2);
    float yy=g.y, tick=fract((yy+.76)/1.46*20.); float big=step(.5,1.-abs(mod(floor((yy+.76)/1.46*20.+.5),5.)-0.)); float ln=smoothstep(.12,.03,min(tick,1.-tick)); if(abs(yy)<.75) gl+=vec3(.75,.9,1.)*ln*step(big>0.?.30:.45,n.x)*step(n.x,.60)*(big>0.?.55:.28);
    acc+=gl; float back=0.; if(tm<99.&&tm<t1+.4) acc+=metal*tr*.55; col=acc; al=clamp(1.-tr*.45+ri,.62,1.); if(tm<t0) col=metal; } 
  else if(hit){ col=metal; al=1.; } }
else if(hit){ col=metal; al=1.; }
float gl=exp(-length(max(abs(p)-vec2(.6,1.),0.))*6.)*(1.-al)*.16*(1.+B*.5)*rim();
col=tone(col); O=vec4(col*al+S*gl,al+gl*.8);
}`.replace(/TAU_/g, "6.2831853");
// ---- Look B: organ holograms -------------------------------------------------------------------
const ORGAN = HEAD + `
float heart(vec3 p,bool det){ float sq=1.-.085*B; vec3 q=p; q.xz/=mix(1.,sq,smoothstep(.45,.0,p.y)); q.y=p.y+ (p.y<.2?-.05*B*(p.y-.2):0.);
float d=cap(q,vec3(.04,.08,.02),vec3(.27,-.60,-.08),.50,.20); d=smin(d,cap(q,vec3(-.2,.02,-.16),vec3(.12,-.48,-.17),.40,.18),.14);
d=smin(d,length((q-vec3(.26,-.16,0.))*vec3(1.,.8,1.))-.36,.12); float at=1.+.05*sin(BP*6.283); d=smin(d,length((q-vec3(-.43,.38,.02))*vec3(1.,.85,1.))-.24*at,.09); d=smin(d,length(q-vec3(.42,.40,.08))-.20*at,.08);
float v=cap(p,vec3(-.02,.3,.0),vec3(-.06,.76,.02),.155,.15); v=smin(v,cap(p,vec3(-.06,.76,.02),vec3(.12,.95,.08),.15,.14),.05); v=smin(v,cap(p,vec3(.12,.95,.08),vec3(.34,.86,.18),.14,.13),.05); v=smin(v,cap(p,vec3(.34,.86,.18),vec3(.4,.4,.26),.13,.12),.05);
v=min(v,cap(p,vec3(-.02,.9,.06),vec3(-.1,1.16,.06),.05,.045)); v=min(v,cap(p,vec3(.12,.98,.08),vec3(.1,1.2,.08),.045,.042)); v=min(v,cap(p,vec3(.25,.95,.13),vec3(.3,1.17,.13),.045,.042));
float u=cap(p,vec3(-.08,.25,-.3),vec3(.14,.62,-.22),.15,.135); u=smin(u,cap(p,vec3(.14,.62,-.22),vec3(.52,.68,-.02),.13,.09),.06); v=smin(v,u,.03);
v=min(v,cap(p,vec3(-.46,.4,.05),vec3(-.4,1.12,.05),.115,.11)); d=smin(d,v,.055); return d; }
float cor(vec2 p){ float d=1.; vec2 a=vec2(.13,.33); for(int i=0;i<9;i++){ float f=float(i+1)/9.; vec2 b=vec2(.13+.17*f+.035*sin(f*9.),.33-1.*f); vec2 q=p-a,e=b-a; d=min(d,length(q-e*clamp(dot(q,e)/dot(e,e),0.,1.))+f*.012); if(i==2||i==4||i==6||i==1){ float s=(i==2||i==6)?-1.:1.; vec2 c=b+vec2(.24*s,-.17); q=p-b;e=c-b; float h=clamp(dot(q,e)/dot(e,e),0.,1.); d=min(d,length(q-e*h+vec2(0,.05*sin(h*3.14)))+.004+h*.010); vec2 g=c+vec2(.03*s,-.16); q=p-c;e=g-c; h=clamp(dot(q,e)/dot(e,e),0.,1.); d=min(d,length(q-e*h)+.012+h*.008);} a=b; }
a=vec2(-.18,.30); for(int i=0;i<6;i++){ float f=float(i+1)/6.; vec2 b=vec2(-.18-.22*sin(f*2.2),.30-.62*f); vec2 q=p-a,e=b-a; d=min(d,length(q-e*clamp(dot(q,e)/dot(e,e),0.,1.))+f*.012); a=b; } return d; }
float lungs(vec3 p){ float br=.94+.1*A; float x=abs(p.x), sd=sign(p.x); vec3 q=vec3(x,p.y,p.z)/br; float d=cap(q*vec3(1.,1.,1.18),vec3(.43,.46,0.),vec3(.56,-.36,0.),.22,.44); d=smax(d,-(length((q-vec3(-.06,-.42,-.1))*vec3(1.,.6,.8))-.27),.10); d=smax(d,-(q.y+.62+.16*(q.x-.3)-.5*(q.x-.5)*(q.x-.5)),.10); float f=abs(q.y+.05-.45*(q.x-.45)*sd+.5*q.z); d+=.02*exp(-f*f*900.); if(sd<0.){ f=abs(q.y-.22+.1*q.x); d+=.018*exp(-f*f*900.)*step(-.1,q.x-.3); } d*=br;
float t=cap(p,vec3(0,1.12,0),vec3(0,.52,0),.085,.082)+.010*sin(p.y*62.); t=smin(t,cap(vec3(x,p.yz),vec3(0,.54,0),vec3(.27,.26,0),.07,.055),.05); return min(d*.86,t); }
float stomach(vec3 p){ float w=.018*sin(p.y*6.-T*1.6); float d=length((p-vec3(.32,.40,0))*vec3(1.,.95,1.05))-.36; d=smin(d,cap(p,vec3(.34,.32,0),vec3(.24,-.26,0),.375+w,.335+w),.12); d=smin(d,cap(p,vec3(.24,-.26,0),vec3(-.16,-.55,0),.325+w,.235-w),.14); d=smin(d,cap(p,vec3(-.16,-.55,0),vec3(-.48,-.36,0),.225,.135),.1); d=smin(d,cap(p,vec3(-.48,-.36,0),vec3(-.66,-.2,.04),.125,.13),.05); d=smin(d,cap(p,vec3(-.66,-.2,.04),vec3(-.74,-.72,.06),.12,.11),.05); d=smin(d,cap(p,vec3(-.74,-.72,.06),vec3(-.4,-.98,.06),.11,.1),.06);
d=smin(d,cap(p,vec3(-.06,1.14,0),vec3(.02,.5,0),.085,.1),.08); d=min(d,1.); return d; }
float drop(vec3 p){ float an=atan(p.z,p.x); p*=1.+.012*sin(p.y*9.-T*3.)+.01*sin(an*3.+T*1.4); float r=length(p.xz), y=p.y+.32; float k=clamp((y)/1.42,0.,1.); float R0=.68*sqrt(max(0.,1.-k))*(1.-.62*smoothstep(0.,1.,k)); float d=y>1.40?length(vec2(r,y-1.40)):y>0.?(r-R0)*.62:length(vec2(r,y))-.68;
for(int i=0;i<5;i++){ float f=float(i), a=T*.7+f*1.2566; vec3 c=vec3(.93*cos(a),-.55+.16*sin(T*1.3+f*2.),.93*sin(a)); d=min(d,length(p-c)-(.045+.025*sin(f*3.7))); } return d; }
float map(vec3 p){ return K==0?heart(p,true):K==1?lungs(p):K==2?stomach(p):drop(p); }
vec3 nor(vec3 q){ vec2 e=vec2(.003,0); return normalize(vec3(map(q+e.xyy)-map(q-e.xyy),map(q+e.yxy)-map(q-e.yxy),map(q+e.yyx)-map(q-e.yyx))); }
void main(){
vec2 p=(gl_FragCoord.xy*2.-R)/min(R.x,R.y)*1.44; float yaw=.38*sin(T*.55), ta=.12; mat2 ry=rot(yaw);
vec3 rd=vec3(0,-sin(ta),cos(ta)), ro=vec3(p.x,0,0)+vec3(0,cos(ta),sin(ta))*p.y-rd*2.6; ro.xz=ro.xz*ry; rd.xz=rd.xz*ry;
vec3 L=normalize(vec3(-.6,.7,-.55)); L.xz=L.xz*ry;
float lo=K==0?-.78:K==1?-.66:K==2?-.78:-.98, hi=K==0?.62:K==1?.68:K==2?.76:.86, lv=mix(lo,hi,P), scan=mix(-1.2,1.3,fract(T*.16));
vec3 col=vec3(0); float al=0., t=1.0, mn=9.; bool hit=false;
for(int i=0;i<90;i++){ float d=map(ro+rd*t); mn=min(mn,d); if(d<.002){hit=true;break;} t+=d*.82; if(t>4.2)break; }
if(hit){ vec3 q=ro+rd*t, n=nor(q); float f=1.-abs(dot(n,rd)), rim=pow(f,2.4); 
  float t1=t+.03; for(int i=0;i<46;i++){ float d=-map(ro+rd*t1); if(d<.001&&t1>t+.05)break; t1+=max(d,.012)*.85; if(t1>4.4)break; } vec3 e=ro+rd*t1;
  float dif=max(0.,dot(n,L)), sp=pow(max(0.,dot(reflect(rd,n),L)),40.);
  float ln=smoothstep(.80,.97,abs(fract(q.y*21.)*2.-1.)), me=K==3?0.:smoothstep(.93,.99,abs(fract(atan(q.z,q.x)*4.8)*2.-1.));
  float tx=fbm(q*vec3(9.,7.,9.)+3.), fib=vn(vec3(q.x*10.+q.y*14.,q.y*4.-q.x*16.,q.z*8.));
  vec3 tint=C; if(K==0) tint=mix(C,vec3(.42,.5,1.),smoothstep(.5,.75,q.y)*step(q.x,-.24)*.8+.75*smoothstep(.0,-.25,q.z)*smoothstep(.42,.62,q.y)*step(q.y,.9)*step(-.24,q.x));
  float below=smoothstep(.015,-.015,q.y-lv-.012*sin(q.x*9.+T*2.)); if(K==0&&q.y>.6) below=mix(.55,below,.3); if(K==2&&(q.y>.8||q.x<-.45)) below=.25; if(K==3&&length(q.xz)>.76) below=1.6;
  col=tint*(.05+.34*dif*(.6+.8*tx)*mix(.35,1.,below))+tint*rim*1.25+mix(tint,vec3(1),.6)*sp*.75; col+=tint*ln*.11*(1.+below)+tint*me*.05;
  if(K==0){ col+=tint*(fib-.5)*.22*below; float c=cor(q.xy); float fr=step(q.z,.05)*step(q.y,.36); float pu=exp(-pow(fract(-q.y*.55+.35-BP)-.5,2.)*26.); col*=1.-.45*fr*smoothstep(.05,.02,c); col+=fr*mix(vec3(1.,.62,.45),vec3(1),.25)*smoothstep(.026,.010,c)*(.42+1.1*pu); col+=tint*B*.22*(.4+rim); }
  // what is inside, seen through the wall
  float th=t1-t, len=0.; vec3 inr=vec3(0); vec3 last=vec3(99); float pr=1.; for(int i=0;i<18;i++){ vec3 w=ro+rd*(t+th*(float(i)+.5)/18.); float wv=.02*sin(w.x*8.+T*2.2)+.015*sin(w.z*10.-T*1.8); float s=w.y-lv-wv; if(s<0.){ float dt=th/18.; len+=dt; if(pr>0.&&i>0) inr+=mix(C,vec3(1),.55)*.55; float g=fbm(w*5.+vec3(0,K==1?-T*.8:T*.25,0)); inr+=C*dt*(K==1?.55:.9)*(.5+g)+C*dt*exp(s*10.)*1.6;
      if(K==3){ vec3 u=w*6.+vec3(0,T*.6,0); float ca=abs(sin(u.x+sin(u.z+T))+sin(u.z*1.2+sin(u.x-T*1.1))); inr+=mix(C,vec3(1),.3)*dt*exp(-ca*3.)*2.6; }
      if(K==2||K==3){ float cs=K==2?.2:.24; vec3 dr=K==2?vec3(.05*sin(T*.7),-.03*T+.03*sin(T*.5),0.):vec3(0,.14*T,0), m=TM*(w-dr); vec3 id=floor(m/cs); if(any(notEqual(id,last))){ last=id; vec3 h=h3(id); if(h1(id+9.)<(K==2?.85:.35)){ float rr=cs*mix(.12,K==2?.31:.22,h.z); vec3 ce=((id+.5+(h-.5)*(1.-2.*rr/cs)*.95)*cs)*TM+dr; vec3 o=ce-ro; float tc=dot(o,rd); o-=rd*tc; float dd=dot(o,o); if(dd<rr*rr&&map(ce)<-rr&&ce.y<lv-rr*.5){ vec3 nn=normalize(rd*-sqrt(rr*rr-dd)-o); float r2=pow(1.-abs(dot(nn,rd)),2.); vec3 bs=K==2?mix(vec3(1.,.66,.22),mix(vec3(.6,.9,.3),vec3(1.,.4,.25),step(.7,h.y)),step(.4,h.y)):C; inr+=K==2?bs*(.12+.6*max(0.,dot(nn,L))+.35*r2):vec3(.7,.9,1.)*(r2*.6+pow(max(0.,dot(reflect(rd,nn),L)),20.)); } } } } } pr=s; }
  col+=inr*(1.-.45*rim); vec3 nb=nor(e); col+=C*pow(1.-abs(dot(nb,rd)),2.5)*.22;
  al=clamp(.35+rim+len*.9+dif*.3,.0,.96); if(K==3&&length(q.xz)>.76){ al=.95; col=C*(.45+.5*dif)+vec3(.8,.95,1.)*(rim*.8+sp); } float sc=exp(-pow((q.y-scan)*16.,2.)); col+=mix(tint,vec3(1),.4)*sc*.45; col*=.93+.07*sin(gl_FragCoord.y*1.7); }
float gl=exp(-max(mn,0.)*8.)*(hit?0.:1.)*(.24+.16*B)*rim();
// projector ring under the organ
vec2 g=vec2(p.x,(p.y+1.14)*5.2); float r=length(g), an=atan(g.y,g.x)+T*.4; float ring=smoothstep(.03,.0,abs(r-.86))*.9+smoothstep(.02,.0,abs(r-.66))*.5+smoothstep(.05,.0,abs(r-.76))*step(.5,fract(an*5.))*.6; float beam=rim()*smoothstep(.9,.0,abs(p.x)*(1.1-.25*p.y))*smoothstep(-1.2,-1.05,p.y)*smoothstep(.6,-1.15,p.y)*.10;
col=tone(col); vec3 o=col*al+S*gl+(1.-al)*(S*ring*.8+S*beam); O=vec4(o,clamp(al+gl*.7+(1.-al)*(ring*.8+beam),0.,1.));
}`;
// ---- Look C: under the microscope ---------------------------------------------------------------
const MICRO = HEAD + `
mat3 axr(vec3 a){ vec3 s=sin(a),c=cos(a); return mat3(c.y*c.z,c.y*s.z,-s.y,s.x*s.y*c.z-c.x*s.z,s.x*s.y*s.z+c.x*c.z,s.x*c.y,c.x*s.y*c.z+s.x*s.z,c.x*s.y*s.z-s.x*c.z,c.x*c.y); }
vec3 flow(){ float push=T*.42+.11*(-cos(BP*6.283)*.5); return K==0?vec3(push*1.6,.0,.0):K==1?vec3(.0,T*.16,-T*.05):K==2?vec3(T*.10,T*.03,0.):vec3(-T*.09,-T*.06,0.); }
float obj(vec3 q,vec3 id,out float m){ vec3 h=h3(id); m=0.; mat3 M=axr(h*6.283+T*(h-.5)*1.3); vec3 p=(q-(h-.5)*.16)*M; float s=.8+.35*h.y;
if(K==0){ p/=s; float r=length(p.xz); float th=.088+.075*smoothstep(.0,.24,r)-.02*smoothstep(.0,.05,.1-r); vec2 u=vec2(r-.18,p.y); float tor=length(vec2(max(abs(r-.13)-.09,0.),p.y))-.082; float dish=-(length(vec3(p.x,abs(p.y)-.30,p.z)*vec3(.9,1.,.9))-.262); return smax(tor,dish,.07)*s*.8; }
if(K==1){ p/=s; m=0.; float a=length(p-vec3(.092,0,0))-.145, b=length(p+vec3(.092,0,0))-.145; return smin(a,b,.035)*s; }
if(K==2){ p/=s*1.05; float a=atan(p.z,p.x), st=1.0471976; float k=floor(a/st+.5); float aa=a-k*st; vec3 c=vec3(length(p.xz)*cos(aa),p.y,length(p.xz)*sin(aa)); float at=length(c-vec3(.17,.02*(mod(k,2.)*2.-1.),0))-.056; float bo=cap(vec3(c.x,c.y,abs(c.z)),vec3(.17,0,0),vec3(.1472,0,.085),.02,.02); vec3 o=c-vec3(.255,.04*(mod(k,2.)*2.-1.),0); float ox=length(o)-.043; float b2=cap(c,vec3(.17,0,0),vec3(.255,.03,0),.017,.017); float d=min(at,min(bo,b2)); m=0.; if(at<=d) m=mod(k+6.,6.)<.5?1.:0.; if(ox<d){d=ox;m=1.;} return d*s*1.05; }
p/=s; float o=length(p)-.15; vec3 q1=vec3(abs(p.x),p.yz); float hh=length(q1-vec3(.142,.105,0))-.088; m=hh<o?1.:0.; return smin(o,hh,.03)*s; }
float mid; vec3 gid;
float map(vec3 p){ p-=flow(); float cs=K==2?.74:K==0?.68:.62; vec3 id=floor(p/cs), q=(fract(p/cs)-.5)*cs; gid=id; float keep=mix(.12,.95,P); if(h1(id+3.3)>keep) { vec3 e=.5*cs-abs(q); mid=0.; return max(min(e.x,min(e.y,e.z)),.0)+.05; } float m; float d=obj(q,id,m); mid=m; vec3 e=.5*cs-abs(q); return min(d,min(e.x,min(e.y,e.z))+.06); }
void main(){
vec2 p=(gl_FragCoord.xy*2.-R)/min(R.x,R.y)*1.12; float r=length(p); float LR=.80; vec3 col=vec3(0); float al=0.; float px=2.24/min(R.x,R.y);
if(r<LR+.02){ vec2 u=p/LR; float bulge=1.+.28*dot(u,u); vec3 ro=vec3(0,0,-1.9), rd=normalize(vec3(u*bulge*.78,1.35)); ro.xy+=.1*vec2(sin(T*.21),cos(T*.17));
  float fb=fbm(vec3(u*2.4,T*.12)+flow()*.6); vec3 bg=C*C*.09+C*.10*pow(fb,1.6); 
  if(K==0){ float w=abs(u.y+.05*sin(u.x*4.+T*.6)); bg+=C*.35*smoothstep(.62,1.0,w)*(.6+.7*fbm(vec3(u*7.+vec2(-T*.3,0),2.))); bg*=1.+.5*B; }
  if(K==1){ vec2 g=u*3.2+vec2(0,-T*.05); float md=9.,m2=9.; for(int y=-1;y<=1;y++)for(int x=-1;x<=1;x++){ vec2 i=floor(g)+vec2(x,y); vec3 h=h3(vec3(i,4.)); float d=length(g-i-.5-(h.xy-.5)*.7)/(1.+.16*A); if(d<md){m2=md;md=d;}else m2=min(m2,d);} bg+=C*(.05+.22*smoothstep(.12,.0,m2-md)+.10*smoothstep(.7,.1,md)*A); }
  if(K==2){ float e=abs(fract(fbm(vec3(u*1.6,T*.05))*7.)-.5); bg+=mix(C,vec3(1.,.7,.2),.4)*.20*smoothstep(.12,.0,e); }
  if(K==3){ vec2 w=u*6.; float ca=abs(sin(w.x+sin(w.y+T))+sin(w.y*1.2+sin(w.x-T*1.1))); bg+=C*exp(-ca*2.6)*.5; }
  float t=.35; bool hit=false; float mn=9.; for(int i=0;i<76;i++){ float d=map(ro+rd*t); if(d<.0025){hit=true;break;} mn=min(mn,d/t); t+=d*.8; if(t>4.4)break; }
  col=bg; if(hit){ float m=mid; vec3 id=gid, q=ro+rd*t; vec2 e=vec2(.003,0); vec3 n=normalize(vec3(map(q+e.xyy)-map(q-e.xyy),map(q+e.yxy)-map(q-e.yxy),map(q+e.yyx)-map(q-e.yyx))); vec3 L=normalize(vec3(-.55,.7,-.6)); float dif=max(0.,dot(n,L)), wrap=max(0.,dot(n,L)*.5+.5), f=pow(1.-max(0.,-dot(n,rd)),3.), sp=pow(max(0.,dot(reflect(rd,n),L)),38.);
    vec3 b=C; if(K==0) b=mix(vec3(.86,.05,.07),vec3(1.,.16,.12),h1(id)); if(K==1) b=mix(vec3(.18,.62,.95),vec3(.45,.9,1.),h1(id)); if(K==2) b=m>.5?vec3(1.,.42,.14):mix(vec3(.45,.72,.16),vec3(.7,.9,.3),h1(id)); if(K==3) b=m>.5?vec3(.85,.95,1.):vec3(.08,.36,.95);
    float gr=.88+.24*vn(q*22.); vec3 c=b*gr*(.10+.95*wrap*wrap)+b*vec3(.6,.8,1.)*f*.9+env(reflect(rd,n),C)*(.08+.5*f)+sp*.75; if(K==0) c+=b*.25*B; float fog=exp(-pow(max(0.,t-.9)*.62,1.6)); float near=smoothstep(.3,.75,t); col=mix(bg,c,fog*near); }
  else col+=C*exp(-mn*40.)*.12;
  // light, dust, lens edge
  float du=0.; for(int i=0;i<3;i++){ vec2 g=u*(5.+float(i)*3.)+flow().xy*(1.+float(i)); vec2 id=floor(g); vec3 h=h3(vec3(id,float(i))); du+=smoothstep(.07,.0,length(fract(g)-.2-.6*h.xy))*h.z; } col+=mix(C,vec3(1),.5)*du*.22;
  col*=mix(1.,.16,smoothstep(.55,1.,dot(u,u))); float hl=smoothstep(.05,.0,abs(length(u-vec2(.0,-.04))-.93))*smoothstep(.2,.95,dot(normalize(u),normalize(vec2(-.6,.8)))); col+=vec3(.7,.9,1.)*hl*.55; float h2=smoothstep(.03,.0,abs(length(u)-.95))*smoothstep(.8,1.,dot(normalize(u),normalize(vec2(.6,-.8)))); col+=C*h2*.6; al=smoothstep(LR+px,LR-px,r); }
// metal ring round the lens
float q=(r-LR-.035)/.035; if(abs(q)<1.){ vec3 n=normalize(vec3(p/r*q,-sqrt(max(0.,1.-q*q)))); vec3 mt=env(reflect(vec3(0,0,1),n),S)*vec3(.8,.9,1.)+vec3(.03,.045,.06); float a2=smoothstep(1.,.85,abs(q)); col=mix(col*al,mt,a2); al=max(al,a2); }
col=tone(col*1.15); O=vec4(col*al,al);
}`;
const SRC = { canister: CANISTER, organ: ORGAN, micro: MICRO }, UNIFORMS = ["R", "T", "P", "B", "A", "BP", "K", "C", "S"];
const KEYS = ["health", "oxygen", "hunger", "thirst"];
const COL = [[1, 0.27, 0.36], [0.35, 0.85, 1], [0.62, 0.9, 0.3], [0.16, 0.5, 1]];
const WARN = [1, 0.66, 0.18], BAD = [1, 0.22, 0.3];
const rgba = (c, a) => `rgba(${c.map((v) => Math.round(v * 255)).join()},${a})`;
const mod1 = (x) => ((x % 1) + 1) % 1;
const beat = (x) => { x = mod1(x); return Math.exp(-((x - 0.1) ** 2) / 0.0022) + 0.5 * Math.exp(-((x - 0.32) ** 2) / 0.003); };
// One breath, 0 to 1: in, a short hold, out.
const breath = (x) => (x < 0.42 ? 0.5 - 0.5 * Math.cos((Math.PI * x) / 0.42) : x < 0.5 ? 1 : 0.5 + 0.5 * Math.cos((Math.PI * (x - 0.5)) / 0.5));

// The airways: grown once, two sides that branch until they reach the edge of the lung.
let TREE;
const rnd = (i) => { const x = Math.sin(i * 91.7 + 3.1) * 43758.5; return x - Math.floor(x); };
const inLung = (x, y) => { const f = Math.max(0, Math.min(1, (0.46 - y) / 0.82)), c = 0.43 + 0.13 * f, r = 0.17 + 0.22 * f; return Math.abs(x - c) < r && y < 0.6 && y > -0.52 && Math.hypot(x + 0.06, (y + 0.42) * 0.6) > 0.32; };
function airways() {
  if (TREE) return TREE; TREE = []; let n = 0;
  const grow = (x, y, a, len, d, s) => { const X = x + Math.cos(a) * len, Y = y + Math.sin(a) * len; if (d > 2 && (!inLung(Math.abs(X), Y))) return; TREE.push([x, y, X, Y, d]); if (d > 7) return; const k = 0.42 + rnd(n++) * 0.25; grow(X, Y, a + k * s, len * (0.74 + rnd(n++) * 0.12), d + 1, s); grow(X, Y, a - (0.45 + rnd(n++) * 0.3) * s, len * (0.7 + rnd(n++) * 0.14), d + 1, s); };
  grow(0.27, 0.26, -0.9, 0.24, 2, 1); grow(0.27, 0.26, 0.5, 0.17, 3, 1); grow(-0.27, 0.26, Math.PI + 0.9, 0.24, 2, -1); grow(-0.27, 0.26, Math.PI - 0.5, 0.17, 3, -1);
  return TREE;
}
function overlay(g, look, key, p, t, W, H, ring, br, wavePos) {
  const st = ring, M = Math.min(W, H);
  if (look === "organ" && key === "o2") {
    const s = M / 2 / 1.44, yaw = Math.cos(0.38 * Math.sin(t * 0.55)), a = br, k = (0.94 + 0.1 * a) * s, X = (x) => W / 2 + x * k * yaw, Y = (y) => H / 2 - y * k, lv = -0.66 + 1.34 * p;
    g.globalCompositeOperation = "lighter"; g.lineCap = "round";
    const wave = wavePos; // where the breath is in the branches
    for (const [x, y, x2, y2, d] of airways()) { const lit = y2 < lv ? 1 : 0.22, w = Math.exp(-((d - wave) ** 2) / 1.6); g.beginPath(); g.moveTo(X(x), Y(y)); g.lineTo(X(x2), Y(y2)); g.strokeStyle = `rgba(${150 + 90 * w | 0},${225 + 30 * w | 0},255,${lit * (0.16 + 0.42 * w)})`; g.lineWidth = Math.max(0.5, M / 210 * (3.4 - d * 0.36)); g.stroke(); if (d > 7) { g.beginPath(); g.arc(X(x2), Y(y2), M / 210 * (1 + 1.5 * a), 0, TAU); g.fillStyle = `rgba(170,240,255,${lit * (0.25 + 0.4 * a)})`; g.fill(); } }
    g.globalCompositeOperation = "source-over";
  }
  if (look === "micro") {
    const cx = W / 2, cy = H / 2, s = M / 2 / 1.12, r = 0.93 * s, N = 60;
    for (let i = 0; i < N; i++) { const f = i / N, on = f < p, a = -Math.PI / 2 + f * TAU, big = i % 15 === 0, sw = Math.exp(-((((t * 0.25) % 1) * p - f) ** 2) / 0.0012) * (on ? 1 : 0); g.beginPath(); g.moveTo(cx + Math.cos(a) * (r - s * (big ? 0.02 : 0)), cy + Math.sin(a) * (r - s * (big ? 0.02 : 0))); g.lineTo(cx + Math.cos(a) * (r + s * 0.055), cy + Math.sin(a) * (r + s * 0.055)); g.strokeStyle = on ? rgba(st.map((v) => v + (1 - v) * sw * 0.8), 0.75 + 0.25 * sw) : "rgba(140,175,205,.2)"; g.lineWidth = Math.max(1, s * 0.03); g.shadowColor = rgba(st, 0.9); g.shadowBlur = on ? 3 + 6 * sw : 0; g.stroke(); }
    g.shadowBlur = 0;
  }
}

// ---- Light: for low-end PCs. Neon rings without the 3D part. The glow, scale, ring and icon are
// painted once into two small pictures; each step only puts those down and adds a few thin lines.
const LIGHT_FPS = 15;
const A0 = Math.PI * 0.75, ARC = Math.PI * 1.5; // the ring starts bottom left and ends bottom right
let icons = null;
const lightIcons = () => (icons ??= [
  "M50 86C24 67 12 52 12 35C12 22 22 14 32 14C41 14 47 19 50 27C53 19 59 14 68 14C78 14 88 22 88 35C88 52 76 67 50 86Z",
  "M43 38C43 29 39 24 33 26C20 31 9 55 9 76C9 87 17 90 27 85C35 81 43 82 43 72ZM57 38C57 29 61 24 67 26C80 31 91 55 91 76C91 87 83 90 73 85C65 81 57 82 57 72ZM50 9V31M50 31L43 41M50 31L57 41",
  "M50 33C42 25 17 23 15 50C14 72 31 91 43 89C47 88 48 86 50 86C52 86 53 88 57 89C69 91 86 72 85 50C83 23 58 25 50 33ZM50 32C49 23 52 16 57 11M56 20C61 12 70 12 76 15C72 22 64 25 56 20Z",
  "M50 9C50 9 20 43 20 62A30 30 0 0 0 80 62C80 43 50 9 50 9ZM35 63A15 15 0 0 0 48 77",
].map((d) => new Path2D(d)));
const lighter = (c, k) => c.map((v) => v + (1 - v) * k);
const sprite = (w, h, q, paint) => { const o = document.createElement("canvas"); o.width = w; o.height = h; const x = o.getContext("2d"); x.scale(q, q); paint(x); return o; };
function drawLight(x, g, p, t, beats, br, w, h, q, edge) {
  const k = g.k, c = COL[k], cx = w / 2, cy = h / 2 + Math.min(w, h) * 0.03, R = Math.min(w, h) / 2 / 1.32, lw = Math.max(2.5, R * 0.13), end = A0 + ARC * p;
  const arc = (o, r, a, b, col, l) => { o.beginPath(); o.arc(cx, cy, r, a, b); o.strokeStyle = col; o.lineWidth = l; o.stroke(); };
  const id = [w, h, q, p.toFixed(3), edge.join()].join("|");
  if (g.lightId !== id) {
    g.lightId = id;
    g.base = sprite(x.canvas.width, x.canvas.height, q, (o) => {
      const disc = o.createRadialGradient(cx, cy, 0, cx, cy, R * 0.8);
      disc.addColorStop(0, rgba(c, 0.26)); disc.addColorStop(0.65, rgba(c, 0.07)); disc.addColorStop(1, rgba(c, 0));
      o.fillStyle = disc; o.beginPath(); o.arc(cx, cy, R * 0.8, 0, TAU); o.fill();
      o.lineCap = "round";
      arc(o, R, A0, A0 + ARC, "rgba(150,185,215,.13)", lw);
      for (let i = 0; i <= 30; i++) { const a = A0 + (ARC * i) / 30, r = R - lw * 1.15, l = i % 5 ? lw * 0.35 : lw * 0.75; o.beginPath(); o.moveTo(cx + Math.cos(a) * r, cy + Math.sin(a) * r); o.lineTo(cx + Math.cos(a) * (r - l), cy + Math.sin(a) * (r - l)); o.strokeStyle = i / 30 <= p ? rgba(lighter(edge, 0.25), 0.75) : "rgba(150,185,215,.22)"; o.lineWidth = Math.max(0.8, lw * 0.14); o.stroke(); }
      if (p > 0.004) {
        const f = o.createConicGradient(A0, cx, cy);
        f.addColorStop(0, rgba(edge, 0.35)); f.addColorStop(Math.min(0.98, (ARC / TAU) * p), rgba(lighter(edge, 0.3), 1)); f.addColorStop(1, rgba(edge, 0.35));
        o.shadowColor = rgba(edge, 0.9); o.shadowBlur = lw * 1.3 * q;
        arc(o, R, A0, end, f, lw);
        o.shadowBlur = lw * 1.5 * q; o.fillStyle = "#fff"; o.beginPath(); o.arc(cx + Math.cos(end) * R, cy + Math.sin(end) * R, lw * 0.32, 0, TAU); o.fill();
      }
    });
    const z = Math.ceil(R * 1.15);
    g.icon = sprite(z * q, z * q, q, (o) => {
      o.translate(z * 0.14, z * 0.14); o.scale((z * 0.72) / 100, (z * 0.72) / 100); o.lineJoin = o.lineCap = "round";
      const f = o.createLinearGradient(0, 0, 0, 100); f.addColorStop(0, rgba(lighter(c, 0.75), 1)); f.addColorStop(1, rgba(lighter(c, 0.1), 1));
      o.fillStyle = rgba(c, 0.2); o.fill(lightIcons()[k]);
      o.shadowColor = rgba(c, 1); o.shadowBlur = z * 0.12 * q; o.strokeStyle = f; o.lineWidth = Math.max(4.5, 130 / z); o.stroke(lightIcons()[k]);
    });
    g.iconSize = z;
  }
  x.setTransform(1, 0, 0, 1, 0, 0); x.drawImage(g.base, 0, 0); x.setTransform(q, 0, 0, q, 0, 0);
  // A light runs along the filled part.
  x.lineCap = "round";
  const head = A0 + ((t * 0.3) % 1.25) * ARC * p;
  for (let i = 0; i < 5; i++) { const b = Math.min(end, head - i * 0.055), a = Math.max(A0, b - 0.05); if (b > a) arc(x, R, a, b, `rgba(255,255,255,${0.7 - i * 0.14})`, lw * 0.4); }
  // Each one moves in its own way: heartbeat, breath, slow orbit, ripples.
  const ringAt = (f, a) => arc(x, R * (0.42 + 0.34 * f), 0, TAU, rgba(lighter(c, 0.4), a), Math.max(0.8, R * 0.022));
  let z = 1;
  if (k === 0) { const f = mod1(beats - 0.1); z = 0.96 + 0.1 * beat(beats); ringAt(f, 0.6 * (1 - f) ** 2); }
  if (k === 1) { z = 0.92 + 0.12 * br; ringAt(br, 0.15 + 0.3 * br); }
  if (k === 2) for (let i = 0; i < 3; i++) { const a = t * 0.7 + (i * TAU) / 3; arc(x, R * 0.68, a, a + 0.5, rgba(lighter(c, 0.4), 0.55), Math.max(0.8, R * 0.028)); }
  if (k === 3) for (const o of [0, 0.5]) { const f = mod1(t * 0.32 + o); ringAt(f, 0.5 * Math.sin(Math.PI * f)); }
  const s = g.iconSize * z;
  x.drawImage(g.icon, cx - s / 2, cy - s / 2, s, s);
}

/** The style picked in Settings, saved on this device. */
export function savedStyle() {
  let v = null;
  try { v = localStorage.getItem("scdash.vitalStyle"); } catch { /* default */ }
  return STYLES.some(([k]) => k === v) ? v : "canister";
}

/** "still": the same pictures without movement, redrawn only when a value changes (least work). */
export function savedMotion() {
  try { return localStorage.getItem("scdash.vitalMotion") === "still" ? "still" : "moving"; } catch { return "moving"; }
}

/**
 * Draws the gauges and keeps them moving.
 * @param {() => { bpm: number, live: boolean }} getState  live: there are real vitals from the game
 */
export class VitalGauges {
  constructor(getState) {
    this.getState = getState;
    this.gauges = [];
    const perf = document.documentElement.classList.contains("perf"); // Performance Mode (theme.js)
    this.style = perf && !isCards(savedStyle()) ? "scan" : savedStyle();
    this.motion = perf ? "still" : savedMotion();
    this.clock = 4; this.beats = 0; this.breaths = 0; // each runs on: a new heart rate never jumps
    this.last = 0; this.due = 0;
    this.cost = { ms: null, fps: 0 }; // graphics-card time for one round of all gauges
    this.times = [];
    this.tick = (t) => { if (perf || isDesign(this.style)) setTimeout(() => requestAnimationFrame(this.tick), 200); else requestAnimationFrame(this.tick); this.frame(t); };
    requestAnimationFrame(this.tick);
  }

  add(canvas, key) { const g = { canvas, k: KEYS.indexOf(key), p: null, shown: null, drawn: "" }; this.gauges.push(g); return g; }

  setStyle(v) {
    try { localStorage.setItem("scdash.vitalStyle", v); } catch { /* this visit only */ }
    this.style = v;
    this.program = null; this.failed = false; this.cost.ms = null; this.due = 0;
    if (v === "light" || isCards(v)) this.release();
  }

  setMotion(v) { try { localStorage.setItem("scdash.vitalMotion", v); } catch { /* this visit only */ } this.motion = v; this.due = 0; }

  /** Gives the graphics memory back. */
  release() { this.gl?.getExtension("WEBGL_lose_context")?.loseContext(); this.gl = this.surface = this.program = this.timer = null; this.query = null; }

  start() {
    const c = (this.surface = document.createElement("canvas"));
    c.width = c.height = 64;
    const gl = (this.gl = c.getContext("webgl2", { alpha: true, premultipliedAlpha: true, antialias: false, powerPreference: "low-power", failIfMajorPerformanceCaveat: !localStorage.getItem("scdash.softwareGl") })); // that setting is for tests on a PC without a graphics card
    if (!gl) { this.failed = true; return; }
    c.addEventListener("webglcontextlost", () => { if (this.gl === gl) { this.gl = this.program = this.timer = this.query = null; } });
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    this.parallel = gl.getExtension("KHR_parallel_shader_compile");
    this.timer = gl.getExtension("EXT_disjoint_timer_query_webgl2");
  }

  /** True when the picked style can be drawn. Compiles in the background where the driver can. */
  prepare() {
    if (this.failed) return false;
    if (!this.gl) this.start();
    const gl = this.gl;
    if (!gl) return false;
    if (!this.program) {
      const sh = (type, src) => { const o = gl.createShader(type); gl.shaderSource(o, src); gl.compileShader(o); return o; };
      const pr = gl.createProgram(), fs = sh(gl.FRAGMENT_SHADER, SRC[this.style]);
      gl.attachShader(pr, sh(gl.VERTEX_SHADER, "#version 300 es\nlayout(location=0) in vec2 a; void main(){ gl_Position=vec4(a,0.,1.); }"));
      gl.attachShader(pr, fs);
      gl.linkProgram(pr);
      this.program = { pr, fs, u: null };
    }
    const p = this.program;
    if (p.u) return true;
    if (this.parallel && !gl.getProgramParameter(p.pr, this.parallel.COMPLETION_STATUS_KHR)) return false;
    if (!gl.getProgramParameter(p.pr, gl.LINK_STATUS)) {
      if (!gl.isContextLost()) { this.failed = true; console.warn("Vitals style can't be drawn on this graphics card:", gl.getShaderInfoLog(p.fs) || gl.getProgramInfoLog(p.pr)); }
      return false;
    }
    p.u = Object.fromEntries(UNIFORMS.map((n) => [n, gl.getUniformLocation(p.pr, n)]));
    return true;
  }

  /** Graphics-card time of one round, where the browser lets us read it. */
  measure() {
    const gl = this.gl, T = this.timer;
    if (!T) return;
    if (this.query?.ended && gl.getQueryParameter(this.query.q, gl.QUERY_RESULT_AVAILABLE)) {
      if (!gl.getParameter(T.GPU_DISJOINT_EXT)) { const ms = gl.getQueryParameter(this.query.q, gl.QUERY_RESULT) / 1e6; this.cost.ms = this.cost.ms == null ? ms : this.cost.ms * 0.9 + ms * 0.1; }
      gl.deleteQuery(this.query.q);
      this.query = null;
    }
    if (!this.query) { this.query = { q: gl.createQuery(), ended: false }; gl.beginQuery(T.TIME_ELAPSED_EXT, this.query.q); }
  }

  frame(now) {
    if (now < this.due) return;
    const dt = Math.min(0.1, (now - (this.last || now)) / 1000);
    // Steps of 1/FPS kept on the beat of the screen, so 60, 120 or 144 Hz all give the same rate.
    this.due = Math.max(this.due + 1000 / FPS, now + 1000 / FPS - 9);
    this.last = now;
    const seen = this.gauges.filter((g) => g.canvas.isConnected && this.inView(g.canvas.parentElement));
    if (!seen.length) return;
    const light = this.style === "light" || isCards(this.style) || !this.prepare();
    if (light) this.due = Math.max(this.due, now + 1000 / LIGHT_FPS - 9);
    this.accentRgb();
    const { bpm, live } = this.getState();
    const still = !live || this.motion === "still" || isDesign(this.style) || document.documentElement.classList.contains("hud-off");
    if (!still) { this.clock += dt; this.beats += (dt * bpm) / 60; this.breaths += dt * Math.min(0.5, Math.max(0.2, (bpm || 60) / 290)); }
    const jobs = [];
    for (const g of seen) {
      const r = g.canvas.getBoundingClientRect(), q = Math.min(devicePixelRatio || 1, 2), s = Math.min(1, MAX_PX / (Math.max(r.width, r.height) * q));
      const w = Math.round(r.width * q * s), h = Math.round(r.height * q * s);
      if (w < 8 || h < 8) continue;
      const to = Math.round((g.p ?? 0) * 100) / 100; // whole percent, as the number shows it
      g.shown = g.shown == null || still ? to : Math.abs(to - g.shown) < 0.002 ? to : g.shown + (to - g.shown) * Math.min(1, dt * 3);
      const id = `${light ? "light" : this.style} ${w} ${h} ${to} ${this.accent}`;
      if (still && g.drawn === id) continue; // already there
      g.drawn = still ? id : "";
      jobs.push([g, w, h]);
    }
    if (!jobs.length) return;
    if (!light) this.measure();
    for (const j of jobs) light ? this.drawFlat(...j) : this.draw(...j);
    if (this.query && !this.query.ended) { this.gl.endQuery(this.timer.TIME_ELAPSED_EXT); this.query.ended = true; }
    this.times.push(now);
    this.trim();
  }

  /** Counts the pictures drawn in the last second. */
  trim() {
    while (this.times[0] < performance.now() - 1000) this.times.shift();
    this.cost.fps = this.times.length;
  }

  inView(c) { const r = c.getBoundingClientRect(); return r.width > 0 && r.bottom > 0 && r.right > 0 && r.top < innerHeight && r.left < innerWidth; }

  draw(g, w, h) {
    const gl = this.gl, { pr, u } = this.program, c = g.canvas, S = this.surface;
    if (c.width !== w || c.height !== h) { c.width = w; c.height = h; }
    const f = Math.max(w, h) <= 220 ? 2 : 1, W = w * f, H = h * f; // small ones are drawn double and shrunk: smooth edges
    if (S.width < W || S.height < H) { S.width = Math.max(S.width, W); S.height = Math.max(S.height, H); }
    const p = g.shown, ring = g.p == null ? [0.35, 0.42, 0.5] : g.p < 0.25 ? BAD : g.p < 0.5 ? WARN : this.accentRgb();
    const br = breath(mod1(this.breaths));
    gl.useProgram(pr);
    gl.viewport(0, 0, W, H);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.uniform2f(u.R, W, H);
    gl.uniform1f(u.T, this.clock % 3600);
    gl.uniform1f(u.P, p);
    gl.uniform1f(u.B, g.k === 0 ? beat(this.beats) : 0);
    gl.uniform1f(u.BP, this.beats % 1000);
    gl.uniform1f(u.A, br);
    gl.uniform1i(u.K, g.k);
    gl.uniform3fv(u.C, COL[g.k]);
    gl.uniform3fv(u.S, ring);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    const x = c.getContext("2d"), q = w / Math.max(1, c.clientWidth);
    x.setTransform(1, 0, 0, 1, 0, 0);
    x.clearRect(0, 0, w, h);
    x.imageSmoothingQuality = "high";
    x.drawImage(S, 0, S.height - H, W, H, 0, 0, w, h);
    x.setTransform(q, 0, 0, q, 0, 0);
    const b = mod1(this.breaths);
    overlay(x, this.style, g.k === 1 ? "o2" : "", p, this.clock, w / q, h / q, ring, br, b < 0.46 ? (b / 0.42) * 9 : 9 - ((b - 0.5) / 0.5) * 9);
  }

  drawFlat(g, w, h) {
    const c = g.canvas, x = c.getContext("2d");
    if (c.width !== w || c.height !== h) { c.width = w; c.height = h; }
    const q = w / Math.max(1, c.clientWidth), edge = g.p == null ? [0.35, 0.42, 0.5] : g.p < 0.25 ? BAD : g.p < 0.5 ? WARN : this.accentRgb();
    x.setTransform(q, 0, 0, q, 0, 0);
    x.clearRect(0, 0, w / q, h / q);
    drawLight(x, g, g.shown, this.clock, this.beats, breath(mod1(this.breaths)), w / q, h / q, q, edge);
  }

  /** The app's accent colour (it changes with the theme), read again once a second. */
  accentRgb() {
    if (!this.acc || performance.now() - this.accAt > 1000) {
      this.accAt = performance.now();
      const probe = document.createElement("canvas").getContext("2d");
      probe.fillStyle = "#3fe0ff";
      probe.fillStyle = getComputedStyle(document.documentElement).getPropertyValue("--cyan").trim() || "#3fe0ff";
      this.accent = probe.fillStyle;
      this.acc = [1, 3, 5].map((i) => parseInt(this.accent.slice(i, i + 2), 16) / 255);
    }
    return this.acc;
  }
}
