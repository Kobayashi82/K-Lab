import { Pause, Play } from "lucide-react";
import { useRef, useState } from "react";

/** El último que ha sonado de cada grupo. */
const ultimos = new Map<string, HTMLAudioElement>();

const reloj = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;

/** Un reproductor. Solo suena uno a la vez: al empezar este se callan los demás. */
export default function Sonido({ src, volumen = 1, grupo }: { src: string; volumen?: number; /** Versiones de lo mismo: al pasar de una a otra, sigue por el mismo segundo. */ grupo?: string }) {
  const audio = useRef<HTMLAudioElement>(null);
  const [suena, setSuena] = useState(false);
  const [va, setVa] = useState(0);
  const [dura, setDura] = useState(0);
  const [roto, setRoto] = useState(false);
  const pulsar = () => {
    const a = audio.current!;
    if (!a.paused) return a.pause();
    for (const o of document.querySelectorAll("audio")) if (o !== a) o.pause();
    a.volume = volumen;
    if (grupo) {
      const antes = ultimos.get(grupo);
      if (antes && antes !== a && antes.isConnected && !antes.ended && antes.currentTime < a.duration) a.currentTime = antes.currentTime;
      ultimos.set(grupo, a);
    }
    a.play().catch(() => {});
  };
  return (
    <div className="sonido">
      <button type="button" aria-label={suena ? "Pausa" : "Escuchar"} disabled={roto} onClick={pulsar}>
        {suena ? <Pause size={15} /> : <Play size={15} />}
      </button>
      <input
        type="range"
        aria-label="Por dónde va"
        min={0}
        max={dura || 1}
        step={0.01}
        value={va}
        disabled={!dura}
        style={{ "--va": `${dura ? (va / dura) * 100 : 0}%` } as React.CSSProperties}
        onChange={(e) => {
          audio.current!.currentTime = Number(e.target.value);
          setVa(Number(e.target.value));
        }}
      />
      <span className="num">{roto ? "no se puede oír" : `${reloj(va)} / ${reloj(dura)}`}</span>
      <audio
        ref={audio}
        src={src}
        preload="metadata"
        onLoadedMetadata={(e) => setDura(e.currentTarget.duration)}
        onTimeUpdate={(e) => setVa(e.currentTarget.currentTime)}
        onPlay={() => setSuena(true)}
        onPause={() => setSuena(false)}
        onEnded={() => setVa(0)}
        onError={() => setRoto(true)}
      />
    </div>
  );
}
