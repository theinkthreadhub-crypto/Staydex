/**
 * The HoReCa One puppy: our own illustration (an asset, like an image) for the idle screen (DESIGN.md §9, "Idle screen").
 * Its fur, ear and accessory colours are the drawing's own colours, not UI colours, so they are fixed here.
 * Motion: tail wag, head tilt, blink, flame / steam / rain / confetti; all stop under "reduce motion".
 */
export type PuppyLook = {
  sleep?: boolean
  head?: 'cap' | 'party'
  neck?: 'collar' | 'muffler'
  body?: 'holi'
  front?: 'chai' | 'diya' | 'confetti' | 'rain' | 'moon'
  back?: 'umbrella'
}

const FUR = '#F2C48D', FUR_DARK = '#E8B47A', PATCH = '#C98A52', LIGHT = '#FBE3C2', EAR = '#A0643A', INK = '#2B1D14'
const RED = '#D7263D', BLUE = '#0071E3', GOLD = '#F4B400'

const css = `
.pup-tail{transform-origin:292px 222px;animation:pup-wag .45s ease-in-out infinite alternate}
@keyframes pup-wag{from{transform:rotate(-14deg)}to{transform:rotate(16deg)}}
.pup-head{transform-origin:150px 215px;animation:pup-tilt 5s ease-in-out infinite}
@keyframes pup-tilt{0%,100%{transform:rotate(0)}30%{transform:rotate(-6deg)}60%{transform:rotate(4deg)}}
.pup-eye{transform-box:fill-box;transform-origin:center;animation:pup-blink 4.5s infinite}
@keyframes pup-blink{0%,93%,100%{transform:scaleY(1)}96%{transform:scaleY(.1)}}
.pup-flame{transform-box:fill-box;transform-origin:50% 100%;animation:pup-flick .35s ease-in-out infinite alternate}
@keyframes pup-flick{from{transform:scale(1,1)}to{transform:scale(.9,1.12)}}
.pup-float{animation:pup-float 2.2s ease-in-out infinite}
@keyframes pup-float{0%,100%{transform:translateY(0);opacity:1}50%{transform:translateY(-8px);opacity:.5}}
@media (prefers-reduced-motion: reduce){.pup-tail,.pup-head,.pup-eye,.pup-flame,.pup-float{animation:none}}
`

export function Puppy({ look = {}, size = 420, label }: { look?: PuppyLook; size?: number; label?: string }) {
  const { sleep, head, neck = 'collar', body, front, back } = look
  return (
    <svg width={size} height={Math.round((size * 370) / 440)} viewBox="-20 -50 440 370" role="img" aria-label={label ?? (sleep ? 'A sleeping puppy' : 'A happy puppy')}>
      <style>{css}</style>
      {back === 'umbrella' && <line x1="150" y1="6" x2="150" y2="120" stroke={INK} strokeWidth="6" />}
      <ellipse cx="205" cy="305" rx="130" ry="14" fill="#000" opacity="0.08" />
      <g className="pup-tail"><path d="M292 222 C335 200 352 160 336 140" fill="none" stroke="#E0A66A" strokeWidth="20" strokeLinecap="round" /></g>
      <ellipse cx="222" cy="232" rx="98" ry="64" fill={FUR} />
      <ellipse cx="208" cy="250" rx="50" ry="32" fill={LIGHT} />
      <path d="M250 190 Q285 180 300 215 Q275 230 250 215 Z" fill={PATCH} opacity="0.55" />
      {body === 'holi' && <g opacity="0.65"><circle cx="250" cy="215" r="22" fill="#AF52DE" /><circle cx="200" cy="262" r="15" fill="#FF4F9A" /><circle cx="290" cy="250" r="12" fill="#30D158" /></g>}
      <rect x="262" y="250" width="36" height="56" rx="18" fill={FUR_DARK} /><ellipse cx="282" cy="303" rx="22" ry="10" fill={LIGHT} />
      <rect x="140" y="252" width="34" height="54" rx="17" fill={FUR} /><ellipse cx="157" cy="303" rx="21" ry="10" fill={LIGHT} />
      <rect x="188" y="254" width="34" height="52" rx="17" fill={FUR} /><ellipse cx="205" cy="303" rx="21" ry="10" fill={LIGHT} />
      <g className="pup-head">
        <path d="M98 108 C60 100 52 170 76 196 C92 210 108 180 104 150 Z" fill={EAR} />
        <path d="M202 108 C240 100 248 170 224 196 C208 210 192 180 196 150 Z" fill={EAR} />
        <circle cx="150" cy="148" r="70" fill={FUR} />
        <path d="M176 110 C200 110 208 136 196 152 C184 160 166 148 164 132 C162 118 168 110 176 110 Z" fill={PATCH} opacity="0.6" />
        {sleep ? (
          <g fill="none" stroke={INK} strokeWidth="5" strokeLinecap="round"><path d="M114 142 Q124 150 134 142" /><path d="M166 142 Q176 150 186 142" /></g>
        ) : (
          <>
            <g className="pup-eye"><ellipse cx="124" cy="140" rx="9" ry="11" fill={INK} /><circle cx="127" cy="135" r="3.2" fill="#fff" /></g>
            <g className="pup-eye"><ellipse cx="176" cy="140" rx="9" ry="11" fill={INK} /><circle cx="179" cy="135" r="3.2" fill="#fff" /></g>
          </>
        )}
        <ellipse cx="108" cy="170" rx="11" ry="7" fill="#F49AA8" opacity="0.55" />
        <ellipse cx="192" cy="170" rx="11" ry="7" fill="#F49AA8" opacity="0.55" />
        <ellipse cx="150" cy="180" rx="40" ry="28" fill={LIGHT} />
        <ellipse cx="150" cy="168" rx="13" ry="9" fill={INK} /><ellipse cx="146" cy="165" rx="4" ry="2.5" fill="#fff" opacity="0.7" />
        {sleep ? (
          <path d="M140 190 Q150 196 160 190" fill="none" stroke={INK} strokeWidth="4" strokeLinecap="round" />
        ) : (
          <>
            <path d="M150 178 V186 M150 186 Q140 196 130 188 M150 186 Q160 196 170 188" fill="none" stroke={INK} strokeWidth="4" strokeLinecap="round" />
            <path d="M143 192 Q150 214 157 192 Z" fill="#F07C8C" />
          </>
        )}
        {neck === 'muffler' ? (
          <>
            <path d="M94 206 Q150 240 206 206" fill="none" stroke={RED} strokeWidth="24" strokeLinecap="round" />
            <rect x="176" y="214" width="26" height="58" rx="8" fill={RED} />
            <path d="M176 236 h26 M176 252 h26" stroke="#fff" strokeWidth="5" />
          </>
        ) : (
          <>
            <path d="M98 210 Q150 236 202 210" fill="none" stroke={BLUE} strokeWidth="10" strokeLinecap="round" />
            <circle cx="150" cy="228" r="10" fill={GOLD} />
          </>
        )}
        {head === 'cap' && <><path d="M90 112 Q150 30 210 112 Z" fill={RED} /><rect x="86" y="102" width="128" height="18" rx="9" fill="#fff" /><circle cx="150" cy="50" r="13" fill="#fff" /></>}
        {head === 'party' && <><path d="M124 88 L150 24 L176 88 Z" fill={BLUE} /><circle cx="142" cy="66" r="4" fill="#FFD60A" /><circle cx="156" cy="50" r="4" fill="#FF375F" /><circle cx="160" cy="76" r="4" fill="#30D158" /><circle cx="150" cy="22" r="8" fill="#FFD60A" /></>}
        {body === 'holi' && <g opacity="0.75"><circle cx="112" cy="122" r="16" fill="#FF4F9A" /><circle cx="196" cy="174" r="12" fill="#30D158" /><circle cx="170" cy="96" r="10" fill="#FFD60A" /></g>}
      </g>
      {back === 'umbrella' && <><path d="M20 70 Q150 -60 280 70 Q248 52 215 70 Q182 52 150 70 Q118 52 85 70 Q52 52 20 70 Z" fill={BLUE} /><circle cx="150" cy="6" r="6" fill="#0058B0" /></>}
      {front === 'chai' && (
        <g>
          <path className="pup-float" d="M70 222 q-8 -12 0 -24 q8 -12 0 -24 M90 222 q-8 -12 0 -24 q8 -12 0 -24" fill="none" stroke="#C7C7CC" strokeWidth="4" strokeLinecap="round" />
          <path d="M54 232 h52 l-7 54 h-38 Z" fill="#fff" stroke="#D1D1D6" strokeWidth="3" />
          <ellipse cx="80" cy="234" rx="24" ry="5" fill="#B9773D" />
          <path d="M106 244 q16 0 14 16 q-2 12 -17 12" fill="none" stroke="#D1D1D6" strokeWidth="6" />
        </g>
      )}
      {front === 'diya' && (
        <g>
          <path d="M40 288 Q80 330 120 288 Z" fill="#D9622B" />
          <path d="M40 288 h80" stroke="#A8431A" strokeWidth="5" strokeLinecap="round" />
          <path className="pup-flame" d="M80 284 C68 268 74 252 80 238 C86 252 92 268 80 284 Z" fill="#FFB020" />
          <path d="M80 282 C75 272 77 262 80 256 C83 262 85 272 80 282 Z" fill="#FFF3B0" />
        </g>
      )}
      {front === 'moon' && (
        <g className="pup-float">
          <path d="M330 -10 A40 40 0 1 0 370 50 A32 32 0 1 1 330 -10 Z" fill={GOLD} />
          <circle cx="290" cy="10" r="5" fill="#FFD60A" /><circle cx="270" cy="50" r="4" fill="#FFD60A" /><circle cx="20" cy="20" r="5" fill="#FFD60A" />
        </g>
      )}
      {front === 'rain' && (
        <g className="pup-float" stroke="#64A8FF" strokeWidth="4" strokeLinecap="round">
          {[[10, 100], [300, 110], [340, 60], [30, 200], [360, 190], [290, 20]].map(([x, y]) => <path key={`${x}${y}`} d={`M${x} ${y} l-6 18`} />)}
        </g>
      )}
      {front === 'confetti' && (
        <g className="pup-float">
          {([[40, 40, '#FF375F', 20], [330, 30, '#FFD60A', -30], [370, 120, '#30D158', 40], [20, 150, '#0A84FF', -15], [300, -20, '#AF52DE', 10], [60, -10, '#FF9F0A', 60]] as const).map(([x, y, c, r]) => (
            <rect key={`${x}${y}`} x={x} y={y} width="9" height="16" rx="3" fill={c} transform={`rotate(${r} ${x} ${y})`} />
          ))}
        </g>
      )}
      {sleep && (
        <g className="pup-float" fill="#64A8FF" fontWeight="800">
          <text x="225" y="80" fontSize="26">z</text><text x="250" y="52" fontSize="34">z</text><text x="282" y="20" fontSize="42">Z</text>
        </g>
      )}
    </svg>
  )
}
