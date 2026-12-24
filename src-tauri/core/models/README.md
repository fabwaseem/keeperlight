# Models

| File | What | Source | Licence |
|---|---|---|---|
| `yunet.onnx` | Finds faces. YuNet 2023mar, 232,589 bytes | [OpenCV Model Zoo](https://github.com/opencv/opencv_zoo/tree/main/models/face_detection_yunet) | MIT, `yunet.LICENSE` |
| `face-landmarks.onnx` | 478 points of one face, used only to measure how far the eyes are open. 4,921,016 bytes | Google's [Face Landmarker](https://ai.google.dev/edge/mediapipe/solutions/vision/face_landmarker) (`face_landmarker.task`, float16, version 1), converted to ONNX by [t9749](https://huggingface.co/t9749/mediapipe-face-landmarker-onnx) | Apache 2.0 |

The conversion was compared with Google's original file (SHA-256 `64184e22…4e0bc9ff`) on 75 faces: the points differ by at most 0.001 pixels.
