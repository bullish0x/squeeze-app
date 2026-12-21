"""CPU OCR helper. Run with the pinned Python environment and an absolute interpreter."""
from contextlib import redirect_stdout
import hashlib
from importlib.metadata import version
from importlib.util import find_spec
import io
import json
from pathlib import Path
import platform
import sys

MAX_JPEG = 8_000_000
MAX_PIXELS = 10_000_000
MAX_DIMENSION = 4096
MAX_TEXT = 12_000

MODELS = {
    "ch_PP-OCRv4_det_infer.onnx": "d2a7720d45a54257208b1e13e36a8479894cb74155a5efe29462512d42f49da9",
    "ch_PP-OCRv4_rec_infer.onnx": "48fc40f24f6d2a207a2b1091d3437eb3cc3eb6b676dc3ef9c37384005483683b",
    "ch_ppocr_mobile_v2.0_cls_infer.onnx": "e47acedf663230f8863ff1ab0e64dd2d82b838fceb5957146dab185a89d6215c",
}


def onnx_runtime_version(system, machine):
    if system == "darwin" and machine == "x86_64":
        return "1.23.2"
    return "1.32.0"


def load_engine():
    for package, expected in (
        ("rapidocr-onnxruntime", "1.4.4"),
        ("onnxruntime", onnx_runtime_version(sys.platform, platform.machine())),
        ("opencv-python-headless", "5.1.0.95"),
    ):
        if version(package) != expected:
            raise ValueError("Unexpected OCR dependency version")
    spec = find_spec("rapidocr_onnxruntime")
    if spec is None or spec.origin is None:
        raise ValueError("RapidOCR is unavailable")
    models = Path(spec.origin).parent / "models"
    for filename, expected in MODELS.items():
        with (models / filename).open("rb") as model:
            if hashlib.file_digest(model, "sha256").hexdigest() != expected:
                raise ValueError("OCR model did not match its pin")

    import cv2
    from rapidocr_onnxruntime import RapidOCR

    cv2.setNumThreads(1)
    return RapidOCR(intra_op_num_threads=1, inter_op_num_threads=1, use_cls=False,
                    det_use_cuda=False, rec_use_cuda=False, cls_use_cuda=False)


def recognize(engine, jpeg):
    import cv2
    import numpy as np
    from PIL import Image

    if not 4 <= len(jpeg) < MAX_JPEG or not jpeg.startswith(b"\xff\xd8") or not jpeg.endswith(b"\xff\xd9"):
        raise ValueError("Expected a bounded JPEG")
    with Image.open(io.BytesIO(jpeg)) as image:
        width, height = image.size
        if (image.format != "JPEG" or not 0 < width <= MAX_DIMENSION or
                not 0 < height <= MAX_DIMENSION or width * height > MAX_PIXELS):
            raise ValueError("JPEG dimensions exceed the input limit")
    pixels = cv2.imdecode(np.frombuffer(jpeg, np.uint8), cv2.IMREAD_COLOR)
    if pixels is None:
        raise ValueError("Unreadable JPEG")
    lines, _ = engine(pixels)
    return {"text": "\n".join(line[1] for line in (lines or []))[:MAX_TEXT]}


def main(args):
    with redirect_stdout(sys.stderr):
        if args == ["--probe"]:
            load_engine()
            result = {"ready": True}
        elif not args:
            jpeg = sys.stdin.buffer.read(MAX_JPEG)
            result = recognize(load_engine(), jpeg)
        else:
            raise ValueError("Unexpected OCR helper argument")
    print(json.dumps(result, ensure_ascii=False))


if __name__ == "__main__":
    try:
        main(sys.argv[1:])
    except Exception:
        print("RapidOCR could not complete this request.", file=sys.stderr)
        sys.exit(1)
