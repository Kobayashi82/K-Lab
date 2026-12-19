"""Conecta ACE Step con el Sandbox de K-Lab. Se ejecuta con su Python.

    python ace_step.py <puerto> <carpeta del programa> <modelo> <vllm|pt>
"""
import os
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "voz"))
from conector import a_wav, servir  # noqa: E402

PROGRAMA, MODELO, MOTOR = Path(sys.argv[2]), sys.argv[3], sys.argv[4]
# Busca sus modelos en la carpeta en la que está.
os.chdir(PROGRAMA)
sys.path.insert(0, str(PROGRAMA))
dit = lm = None


def cargar(d):
    global dit, lm
    from acestep.gpu_config import get_gpu_config, set_global_gpu_config
    from acestep.handler import AceStepHandler
    from acestep.llm_inference import LLMHandler
    gpu = get_gpu_config()
    set_global_gpu_config(gpu)
    # Turbo cabe entero y va mucho más rápido así. XL no: como su lanzador, comprimido y fuera de la gráfica mientras no lo usa.
    ajustes = {} if "xl" not in MODELO else {"offload_dit_to_cpu": gpu.offload_dit_to_cpu_default, "quantization": "int8_weight_only" if gpu.quantization_default else None}
    dit, lm = AceStepHandler(), LLMHandler()
    msg, bien = dit.initialize_service(project_root=str(PROGRAMA), config_path=MODELO, device="auto", use_flash_attention=dit.is_flash_attention_available("auto"), offload_to_cpu=True, **ajustes)
    if not bien:
        raise RuntimeError(f"no ha cargado el modelo de música: {msg}")
    msg, bien = lm.initialize(checkpoint_dir=str(PROGRAMA / "checkpoints"), lm_model_path="acestep-5Hz-lm-1.7B", backend=MOTOR, device="auto", offload_to_cpu=True)
    if not bien:
        raise RuntimeError(f"no ha cargado el modelo de letras: {msg}")


def componer(d):
    from acestep.inference import GenerationConfig, GenerationParams, generate_music
    letra, semilla = (d.get("lyrics") or "").strip(), int(d.get("seed") or 0)
    p = GenerationParams(caption=d["input"], lyrics=letra or "[Instrumental]", instrumental=not letra, vocal_language=(d.get("lang") or "unknown") if letra else "unknown",
                         duration=float(d["duration"]), thinking=True, use_cot_caption=False, use_cot_language=False, inference_steps=8, shift=1.0, seed=semilla)
    with tempfile.TemporaryDirectory(prefix="klab-ace-step-") as tmp:
        r = generate_music(dit, lm, p, GenerationConfig(batch_size=1, audio_format="flac", use_random_seed=False, seeds=[semilla]), save_dir=tmp)
        if not r.success or not r.audios:
            raise RuntimeError(r.error or r.status_message or "no ha hecho la canción")
        return a_wav(Path(r.audios[0]["path"]).read_bytes())


servir(int(sys.argv[1]), cargar, componer=componer)
