"""Material fields in the drake sculpt's two authored surface frames.

Coordinates run in the direction of growth. The shader input remains
ordinary glTF: pigment, perceptual roughness and tangent-space slope.
"""
from math import tau
import numpy as np


def _falloff(x):
    return np.exp(-np.minimum(x*x, 30.))


def _ease(low, high, x):
    t = np.clip((x-low)/(high-low), 0., 1.)
    return t*t*(3-2*t)


def plumage(x, y, grain, dye, noise, rng):
    """32 vanes, each with different barb spacing, grouping and pigment."""
    # Geometry uses a 64 mm swatch with eight columns and four rows.
    # The rachis runs up the middle of the lane. The lower pixel margin
    # sits below the root and the upper margin beyond the rounded tip.
    col = (8*x).astype(int)
    row = (4*y).astype(int)
    def per_vane(lo, hi):
        return rng.uniform(lo, hi, size=(4,8)).astype(np.float32)[row, col]
    u = (x*8-col-.5).astype(np.float32)*2.
    v = (y*4-row).astype(np.float32)
    distance = np.abs(u)
    fade = _ease(0., .09, v)*_ease(1., .91, v)*_ease(1., .84, distance)
    soft = noise(92,29)
    centre = .012*noise(31,23)
    # Two webs comb away from the shaft. They sweep nearer parallel
    # towards the point. Split the fibres into locks of varying breadth.
    across = np.abs(u-centre)
    s = across*(.15+.20*v+.125*across)*per_vane(.76, 1.16)
    split = noise(53, 104)
    f = (v-s)*per_vane(39.,57.) + per_vane(0.,2.)
    f += .10*soft + .15*noise(37,66) + .05*noise(99,104)
    barbs = np.cos(tau*f)
    lock = np.sin(tau*(f*.213+.13*split))
    fissure = (.5-.5*barbs)**3*(.6+.23*lock)
    cleft = _ease(.72, 1., -lock)*_ease(.29,.81, across)
    rachis = _falloff(across/(.017+.029*(1.-v)))
    shade = _falloff((across-.04)/.034)
    strand = noise(440,47)*.61+noise(225,26)*.39
    # Individual barbules disappear down the mip chain long before an
    # entire vane does. Loose bundles follow the shaft for several mm
    # before peeling away. A coarser comb and a fine one preserve that
    # direction both in a portrait and on the operator card.
    taper = 1.-.49*_ease(.44,.94,v)
    aligned = (u-centre-.06*soft)*taper
    roots = aligned*per_vane(2.48,3.7) + per_vane(0.,1.)
    ribbons = np.cos(tau*(roots+.092*split-.25*v*distance))
    fringe = np.sin(tau*(roots*1.85+.16*noise(48,51)))
    tuft = .44*noise(36,10)+.24*noise(88,17)+.32*ribbons+.24*fringe
    notch = _ease(.53,.99,v)*_ease(.23,.87,-ribbons)
    variation = per_vane(-1.,1.)
    # Dark roots and optically richer, less fluffy distal webs. The
    # material palette provides the actual hues for the different tracts.
    green = .29*soft+.16*dye+.21*variation+.16*lock+.19*tuft
    light = (.749+.054*strand+.021*grain+.025*dye+.145*tuft + fade*(
        .126*barbs-.19*fissure+.064*lock-.12*cleft+.082*rachis-.066*shade
        +.073*(v-.49)+.028*variation+.03*split-.17*notch))
    pigment = np.stack((light-.024*green,light+.038*green,
                        light-.059*green+.023*strand), axis=2)
    micro = .5*strand+.35*soft+.13*grain
    height = .31*micro+.93*tuft+fade*(.49*barbs-.81*fissure+.44*lock-.35*cleft+1.28*rachis-.28*shade-.62*notch)
    rough = .844+.037*dye+.037*strand-.123*tuft+fade*(.088*fissure+.09*cleft-.055*barbs-.059*rachis-.042*lock)
    return pigment, rough, height


def bill(x, y, grain, dye, noise):
    """Both halves of the bill share a 280 mm square, laid flat by arc length."""
    # Distance to centreline, and distance from the back towards the nail.
    u = (x-.5)*280
    v = y*280
    # Samples of transverse distance from the ridge to the edge of the
    # sculpt. Narrow over the bridge, then flare and wrap around the tip.
    breadth = np.interp(v, [60,73,101,110,126,130,150,168,190,218,246,261,267,269],
                        [105,102,85,79,71,70,63,62,64,68,60,42,26,8]).astype(np.float32)
    edge = breadth-np.abs(u)+.63*noise(64)
    rim = _ease(7.,.75,edge)
    sides = _ease(34.,6.,edge)
    base = _ease(174.,79.,v+3.*dye)
    wax = _falloff((v-251.)/17.) * _falloff(u/36.)
    pits = _ease(1.26,2.95, noise(304)+.41*grain+.22*noise(99))
    growth = .42*noise(119,21)+.58*noise(326,32)
    grainline = noise(136,45)*.42 + noise(522,81)*.58
    # A faint band of olive colour around each nostril. Scattered dense
    # islands of pigment break up the transition into the feather roots.
    pore = ((np.abs(u)-26.2)/6.1)**2+((v-130.)/11.8)**2
    nostril = np.exp(-pore*.62)
    cloud = .49*dye+.28*noise(29)+.23*noise(67)+.12*grainline
    mottling = _ease(.16,1.10,-cloud+.27*nostril)
    speck = _ease(1.74,2.51, noise(94)+.28*noise(235)-.50*cloud)
    freckle = (speck+.48*pits)*(.06+.60*base+.38*sides)
    olive = .49*nostril+.31*base+.24*mottling+.08*sides
    polish = .43*wax+.28*rim+.25*_falloff(u/8.)
    # Fine arcs left by the bill growing towards the tip. Their spacing
    # drifts irregularly over the softer ridge and worn leading edge.
    marks = np.cos(tau*(v*.55+.0016*u*u+.71*cloud+.09*grainline))
    ridges = np.maximum(0., marks)**7*_ease(126.,230.,v)
    wear = _ease(.93,1.5,-growth)*_ease(.21,.96,wax+.77*sides)
    # The fine line of paler horn follows the lip, with short transverse
    # grooves where the upper and lower edges meet towards the cheek.
    edge_lip = _falloff((edge-3.6)/2.2)
    grooves = _ease(.62,1., np.cos(tau*(.49*v+.13*grainline)))
    grooves *= edge_lip*_ease(227.,162.,v)
    # Scattered short abrasions in the outer horn. These are stationary
    # on the bill even where the lip curls under the front edge.
    scuff = np.zeros_like(x)
    rng = np.random.default_rng(1904)
    for i in range(43):
        cy = rng.uniform(122,258)
        cx = rng.uniform(-54,54)
        angle = rng.uniform(-.94,.94)
        # Process a tight region around each mark to bound bake time.
        iy,ix = round(cy*x.shape[0]/280), round((140+cx)*x.shape[1]/280)
        box = np.s_[iy-68:iy+69,ix-68:ix+69]
        dx,dy = u[box]-cx,v[box]-cy
        distance = (dx*np.sin(angle)+dy*np.cos(angle))/rng.uniform(1.8,8.4)
        width = dx*np.cos(angle)-dy*np.sin(angle)+.27*distance**2+.068*grain[box]
        scuff[box] += _falloff(distance)*_falloff(width/rng.uniform(.14,.29))
    scuff *= .31+.55*wax+.64*sides
    ridge = _falloff((np.sqrt(pore)-1.02)/.17)
    light = (.902+.043*dye+.039*growth+.027*grainline+.013*grain
             -.258*freckle-.062*pits-.068*mottling+.052*wear+.069*rim-.023*ridges
             -.14*grooves+.038*edge_lip+.149*scuff-.16*ridge)
    pigment = np.stack((light-.15*olive+.026*polish,
                        light-.095*olive-.069*sides+.035*rim+.064*edge_lip,
                        light-.15*olive-.072*sides+.091*wear+.143*rim+.124*edge_lip+.22*scuff),axis=2)
    height = (.26*grainline+.14*grain+.15*growth-.96*pits-.51*freckle
              + .08*cloud-.31*ridges-.34*wear+.15*noise(115,130)
              + .36*edge_lip-.40*grooves-.71*scuff+.38*ridge)
    rough = .858+.071*growth+.059*dye+.063*grainline+.09*freckle+.094*pits-.12*polish+.042*wear+.131*scuff
    # UVs follow the keratin. Tarnish collects at the soft base and
    # around the nares, while travel across the rim polishes bare horn.
    stain = .052*olive+.22*freckle+.09*ridge+.11*ridges+.127*grooves
    fracture = _ease(.60,1.42, -growth+.35*cloud)*(.47*base+.34*sides)
    buff = (.34*wear+.41*scuff+.24*edge_lip)*(1.-.76*base)
    light = buff-stain-.23*fracture+.04*grainline+.064*cloud
    pigment += np.stack((light+.052*base,light-.025*base,light+.41*buff),axis=2)
    height += (.26*growth-.60*scuff-.84*ridges-.47*freckle-.34*fracture)
    rough += (.065*cloud-.18*buff+.08*fracture)
    # One continuous nail. Follow the curved tip over both faces and
    # let a narrow, irregular transition show the softened horn beneath.
    ridge = (u/13.2)**2 + ((v-264.)/12.8)**2
    ridge += .036*cloud+.051*noise(53)+.025*growth
    ridge += (.094*cloud+.047*grainline+.18*wear-.083*scuff)
    nail = _ease(1.075,.85,ridge)
    boundary = _falloff((ridge-.94)/.155)
    patina = .82+.16*growth+.18*grainline+.24*cloud+.08*grain+.39*rim
    tip = np.stack((.033*patina+.016*rim, .051*patina+.02*boundary,
                    .187*patina+.065*rim),axis=2)
    tip += (.26*boundary+.22*scuff+.084*wear)[:,:,None]
    pigment = (1.-nail[:,:,None])*pigment + nail[:,:,None]*tip
    height += .05*nail*growth-.17*boundary
    rough = (1.-nail)*rough+nail*(.712+.058*grainline+.042*growth+.028*cloud)
    return pigment, rough, height
