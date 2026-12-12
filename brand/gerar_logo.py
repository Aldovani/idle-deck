import math, os, sys
OUT=sys.argv[1] if len(sys.argv)>1 else 'final'
os.makedirs(OUT,exist_ok=True)
ORANGE="#E9893B"; INK="#141519"; CREAM="#F3ECE2"; TILE="#17181C"
def P(x,y): return f"{x:.1f} {y:.1f}"
A=math.radians(-15); U=(math.cos(A),math.sin(A)); N=(math.sin(A),-math.cos(A))  # N points "up" relative to axis
C1=(70,150); R1=50
def at(d,o=0): return (C1[0]+U[0]*d+N[0]*o, C1[1]+U[1]*d+N[1]*o)
def circle(c,r): x,y=c; return f"M{P(x-r,y)}a{r} {r} 0 1 0 {2*r} 0a{r} {r} 0 1 0 {-2*r} 0Z"
def hull(c1,r1,c2,r2):
    (x1,y1),(x2,y2)=c1,c2; dx,dy=x2-x1,y2-y1; d=math.hypot(dx,dy); a=math.atan2(dy,dx); b=math.acos((r1-r2)/d)
    p=lambda c,r,t:(c[0]+r*math.cos(t),c[1]+r*math.sin(t))
    A1,A2=p(c1,r1,a+b),p(c1,r1,a-b); B1,B2=p(c2,r2,a+b),p(c2,r2,a-b)
    return f"M{P(*A2)}L{P(*B2)}A{r2} {r2} 0 0 1 {P(*B1)}L{P(*A1)}A{r1} {r1} 0 1 1 {P(*A2)}Z"
def head(small=False, fill="#000"):
    snout_end=at(132); nose=at(156); 
    body=hull(C1,R1,snout_end,16)
    holes=""
    if small:
        holes=circle(at(54,18),13)
    else:
        e=at(58,16)
        holes=circle(e,10)
        # brow: crescent above eye, swept toward snout
        b0,b1,b2,b3=at(38,22),at(62,43),at(100,22),at(64,30)
        holes+=f"M{P(*b0)}Q{P(*b1)} {P(*b2)}Q{P(*b3)} {P(*b0)}Z"
        # cheek: small crescent under eye
        c0,c1,c2,c3=at(42,0),at(64,-16),at(96,4),at(66,-4)
        holes+=f"M{P(*c0)}Q{P(*c1)} {P(*c2)}Q{P(*c3)} {P(*c0)}Z"
    s=f'<path fill="{fill}" fill-rule="evenodd" d="{body}{holes}"/>'
    s+=f'<path fill="{fill}" d="{circle(nose, 13 if not small else 15)}{circle(at(-6,48), 17 if not small else 20)}"/>'
    if not small:
        p=at(61,15); s+=f'<path fill="{fill}" d="{circle(p,4.5)}"/>'
    return s
# center the head in 256: compute bbox roughly
def bbox():
    pts=[]
    for t in range(0,360,5):
        r=math.radians(t)
        pts.append((C1[0]+R1*math.cos(r),C1[1]+R1*math.sin(r)))
        n=at(156); pts.append((n[0]+13*math.cos(r),n[1]+13*math.sin(r)))
        e=at(-6,48); pts.append((e[0]+17*math.cos(r),e[1]+17*math.sin(r)))
    xs=[p[0] for p in pts]; ys=[p[1] for p in pts]
    return min(xs),min(ys),max(xs),max(ys)
x0,y0,x1,y1=bbox(); w,h=x1-x0,y1-y0
pad=(256-max(w,h))/2
tx=(256-w)/2-x0; ty=(256-h)/2-y0-4   # optical: slightly above centre
print("bbox",round(w),round(h))
def sym(small=False, fill="#000", extra=""):
    return f'<g transform="translate({tx:.1f} {ty:.1f})">{head(small,fill)}</g>'
SVG=lambda vb,body,title="Quati": f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vb}"><title>{title}</title>{body}</svg>\n'
# wordmark: monoline lowercase "quati"
W=24; r=44; yb=128
def bowl(cx): return f'<circle cx="{cx}" cy="{yb}" r="{r}" fill="none"/>'
def line(x,y0,y1,cap="round"): return f'<path d="M{x} {y0}V{y1}" stroke-linecap="{cap}"/>'
def word(color):
    g=[]
    # q (descender becomes a ringed tail)
    g+= [bowl(56), line(100,84,236)]
    # u
    g+= [f'<path d="M152 84V{yb}A{r} {r} 0 0 0 240 {yb}" fill="none"/>', line(240,84,172)]
    # a
    g+= [bowl(336), line(380,84,172)]
    # t
    g+= [line(450,52,172), f'<path d="M426 84H478" stroke-linecap="round"/>']
    # i
    g+= [line(526,84,172), f'<circle cx="526" cy="46" r="14" fill="{color}" stroke="none"/>']
    return f'<g fill="none" stroke="{color}" stroke-width="{W}">{"".join(g)}</g>'
WVB="-14 0 568 256"
def lockup_h(symc,wordc):
    s=0.62
    return SVG("0 0 640 256", f'{sym(fill=symc)}<g transform="translate(262 18) scale({s})">{word(wordc)}</g>')
def lockup_v(symc,wordc):
    return SVG("0 0 360 380", f'<g transform="translate(52 0)">{sym(fill=symc)}</g><g transform="translate(22 228) scale(.56)">{word(wordc)}</g>')
files={
 'quati-simbolo.svg': SVG("0 0 256 256", sym()),
 'quati-simbolo-cor.svg': SVG("0 0 256 256", sym(fill=ORANGE)),
 'quati-simbolo-pequeno.svg': SVG("0 0 256 256", sym(True)),
 'quati-nome.svg': SVG(WVB, word("#000")),
 'quati-horizontal.svg': lockup_h("#000","#000"),
 'quati-horizontal-cor.svg': lockup_h(ORANGE,INK),
 'quati-horizontal-escuro.svg': lockup_h(ORANGE,CREAM),
 'quati-empilhado-cor.svg': lockup_v(ORANGE,INK),
 'quati-app-icon.svg': SVG("0 0 256 256", f'<rect width="256" height="256" rx="56" fill="{TILE}"/><g transform="translate(128 128) scale(.84) translate(-128 -128)">{sym(fill=ORANGE)}</g>'),
}
for k,v in files.items(): open(f'{OUT}/{k}','w').write(v)
