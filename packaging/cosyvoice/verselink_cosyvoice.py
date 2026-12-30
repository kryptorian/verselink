"""Lets VerseLink's Squad radio speak with CosyVoice. Part of VerseLink, made by TCF.

Put this file into your CosyVoice folder (the one with "cosyvoice" and "pretrained_models" in it) and run
it with CosyVoice's own Python:

  python verselink_cosyvoice.py --model_dir pretrained_models/Fun-CosyVoice3-0.5B
  python verselink_cosyvoice.py --model_dir pretrained_models/CosyVoice-300M-Instruct

It answers on this PC only (http://127.0.0.1:50000), saves nothing, and understands the same requests as the
example server that comes with CosyVoice.
"""
import argparse
import os
import sys
import tempfile
import threading

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.join(HERE, "third_party", "Matcha-TTS")]

import numpy as np
import uvicorn
from fastapi import FastAPI, File, Form, HTTPException, Response, UploadFile

app = FastAPI(docs_url=None, redoc_url=None, openapi_url=None)
model = None
# One line at a time: the model isn't made for several at once.
turn = threading.Lock()


def sound(make):
    with turn:
        try:
            parts = [p["tts_speech"].cpu().numpy().reshape(-1) for p in make()]
        except Exception as e:
            raise HTTPException(500, f"{type(e).__name__}: {e}")
    if not parts:
        raise HTTPException(500, "CosyVoice made no sound.")
    pcm = (np.clip(np.concatenate(parts), -1.0, 1.0) * 32767).astype("<i2").tobytes()
    return Response(pcm, media_type="application/octet-stream", headers={"x-sample-rate": str(model.sample_rate)})


def is_first():
    return type(model).__name__ == "CosyVoice"


@app.get("/")
def about():
    return {"model": type(model).__name__, "sample_rate": model.sample_rate}


# CosyVoice 300M Instruct: a built-in speaker and a description of how they talk.
@app.post("/inference_instruct")
def instruct(tts_text: str = Form(), spk_id: str = Form(), instruct_text: str = Form(), speed: float = Form(1.0)):
    if not is_first():
        raise HTTPException(400, "This is a newer CosyVoice. Pick CosyVoice 3 in VerseLink.")
    known = model.list_available_spks()
    if not known:
        raise HTTPException(500, "This model has no speakers. Use CosyVoice-300M-Instruct.")
    who = spk_id if spk_id in known else known[0]
    return sound(lambda: model.inference_instruct(tts_text, who, instruct_text, stream=False, speed=speed))


# CosyVoice 3 (and 2): a short sample of the voice and an instruction.
@app.post("/inference_instruct2")
def instruct2(tts_text: str = Form(), instruct_text: str = Form(), prompt_wav: UploadFile = File(), speed: float = Form(1.0)):
    if is_first():
        raise HTTPException(400, "This is CosyVoice 300M. Pick CosyVoice 300M Instruct in VerseLink.")
    # CosyVoice reads the sample several times, so it needs a file.
    f = tempfile.NamedTemporaryFile(suffix=".wav", delete=False)
    try:
        with f:
            f.write(prompt_wav.file.read())
        return sound(lambda: model.inference_instruct2(tts_text, instruct_text, f.name, stream=False, speed=speed))
    finally:
        os.unlink(f.name)


if __name__ == "__main__":
    a = argparse.ArgumentParser()
    a.add_argument("--model_dir", default="pretrained_models/Fun-CosyVoice3-0.5B")
    a.add_argument("--port", type=int, default=50000)
    a.add_argument("--host", default="127.0.0.1", help="0.0.0.0 lets other PCs in your network use it")
    a = a.parse_args()
    from cosyvoice.cli.cosyvoice import AutoModel

    model = AutoModel(model_dir=a.model_dir)
    uvicorn.run(app, host=a.host, port=a.port)
