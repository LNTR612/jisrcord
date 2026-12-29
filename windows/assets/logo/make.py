# Draws jisrcord.svg: J and C as a sticker, black and red
import math,io
def c(cx,cy,R,r,a):
    p=lambda q,t:(cx+q*math.cos(t),cy+q*math.sin(t)); t=math.radians(a)
    o1,o2,i2,i1=p(R,-t),p(R,t),p(r,t*1.12),p(r,-t*1.12)
    return 'M%.1f %.1fA%d %d 0 1 0 %.1f %.1fL%.1f %.1fA%d %d 0 1 1 %.1f %.1fZ'%(*o1,R,R,*o2,*i2,r,r,*i1)
C=c(356,346,118,53,42)
J='M208 34H284V214A106 106 0 0 1 72 214V194H148V214A30 30 0 0 0 208 214Z'
T='rotate(-12 180 180) translate(-4 16)'
arch='M-30 20V2A30 30 0 0 1 30 2V20H12V4A12 12 0 0 0 -12 4V20Z' # a small bridge
spots=[(262,306,-28),(296,412,22),(384,436,-12),(366,252,10),(452,400,-34),(440,270,34)]
svg='''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">
<title>Jisrcord</title>
<defs><clipPath id="j"><path d="%s"/></clipPath><clipPath id="c"><path d="%s"/></clipPath></defs>
<g fill="#fff" stroke="#fff" stroke-width="50" stroke-linejoin="round"><path transform="%s" d="%s"/><path d="%s"/></g>
<g transform="%s" stroke-linejoin="round"><path d="%s" fill="#1d1a1b" stroke="#1d1a1b" stroke-width="12"/>
<g clip-path="url(#j)" fill="#403638"><rect x="188" y="62" width="62" height="84" rx="14" transform="rotate(24 219 104)"/><rect x="236" y="160" width="80" height="74" rx="14" transform="rotate(-20 276 197)"/><rect x="50" y="226" width="92" height="74" rx="14" transform="rotate(20 96 263)"/><rect x="164" y="268" width="70" height="60" rx="14" transform="rotate(-14 199 298)"/></g></g>
<path d="%s" fill="#d81f33" stroke="#d81f33" stroke-width="12" stroke-linejoin="round"/>
<g clip-path="url(#c)" fill="#f4707c">%s</g>
</svg>
'''%(J,C,T,J,C,T,J,C,''.join('<path transform="translate(%d %d) rotate(%d)" d="%s"/>'%(x,y,a,arch) for x,y,a in spots))
io.open(__file__.replace('make.py','jisrcord.svg'),'w',newline='\n').write(svg)
