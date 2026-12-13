// Rasterize Lucide's stroke icons for native Bevy. Commit the results for cargo-only builds.
import { copyFile, mkdir } from 'node:fs/promises'
import {
  Bell, Flame, Gauge, Camera, Focus, RotateCcw, RotateCw, Maximize2, X, Menu, MapPinned, ChevronLeft, ChevronRight, ArrowRight, Eye, CircleHelp, SlidersHorizontal, Volume2, VolumeX, Music2, PlugZap, Car, BusFront, Clock, Minus, Layers, Settings2,
  Wallet, Zap, Star, Hammer, Wrench, Coins, ChartNoAxesColumnIncreasing,
  Play, Pause, FastForward, ChevronDown, TriangleAlert, Plus, MapPin, BookOpen, Trophy,
  ChevronsUp, CircleCheck, ShieldCheck, Shield, LockKeyhole, Megaphone, ScanLine, BatteryCharging, TrendingUp,
} from 'lucide'
import sharp from 'sharp'

const glyphs = {
  upgrade: ChevronsUp, check: CircleCheck, shield: Shield, protected: ShieldCheck, lock: LockKeyhole,
  marketing: Megaphone, detect: ScanLine, battery: BatteryCharging, growth: TrendingUp,
  camera: Camera, focus: Focus, left: RotateCcw, right: RotateCw, fit: Maximize2, close: X,
  menu: Menu, sites: MapPinned, prev: ChevronLeft, next: ChevronRight, arrow: ArrowRight,
  eye: Eye, help: CircleHelp, settings: SlidersHorizontal, sound: Volume2, mute: VolumeX, music: Music2,
  plug: PlugZap, car: Car, bus: BusFront, clock: Clock, minus: Minus, layers: Layers, tune: Settings2,
  wallet: Wallet, zap: Zap, star: Star, hammer: Hammer, wrench: Wrench, coins: Coins,
  reports: ChartNoAxesColumnIncreasing, play: Play, pause: Pause, fast: FastForward, down: ChevronDown,
  bell: Bell, flame: Flame, gauge: Gauge,
  alert: TriangleAlert, plus: Plus,
  pin: MapPin, ledger: BookOpen, trophy: Trophy, warning: TriangleAlert,
}
await mkdir('art/icons', {recursive:true})
await copyFile('node_modules/lucide/LICENSE', 'art/icons/LICENSE')
for (const [name, nodes] of Object.entries(glyphs)) {
  const solid = ['play','pause','fast','star','zap','alert'].includes(name)
  const lines = nodes.map(([tag, attrs]) => {
    const params = Object.entries(attrs).map(([key,value]) => `${key}="${value}"`).join(' ')
    return `<${tag} ${params}/>`
  }).join('')
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="-3 -3 30 30"
    fill="${solid ? 'white' : 'none'}" stroke="white" stroke-width="2" stroke-linecap="round"
    stroke-linejoin="round">${lines}</svg>`
  await sharp(Buffer.from(svg)).png().toFile(`art/icons/${name}.png`)
}
