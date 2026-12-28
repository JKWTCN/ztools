// Adapted from z7ii-extensions/releases/composition_reference.html.
export const referenceWidth = 360;
export const referenceHeight = 240;
const headerSize = 128;
const stride = 368;
export const referenceBytes = headerSize + stride * referenceHeight * 4;

export async function decodeReferenceImage(file: File): Promise<ImageBitmap | HTMLImageElement> {
  const bytes = new Uint8Array(await file.slice(0, 8).arrayBuffer());
  const isPng = [137, 80, 78, 71, 13, 10, 26, 10].every((byte, index) => bytes[index] === byte);
  const isJpeg = bytes[0] === 255 && bytes[1] === 216 && bytes[2] === 255;
  if (!isPng && !isJpeg) throw new Error("请选择有效的 JPG 或 PNG 文件。");

  if (typeof createImageBitmap === "function") {
    try {
      return await createImageBitmap(file, { imageOrientation: "from-image" });
    } catch {
      // The native image element can decode some files that ImageBitmap rejects.
    }
  }
  const url = URL.createObjectURL(file);
  try {
    const image = new Image();
    image.src = url;
    await image.decode();
    return image;
  } catch {
    throw new Error("图片读取失败，请选择另一张 JPG 或 PNG。");
  } finally {
    URL.revokeObjectURL(url);
  }
}

export function encodeReference(pixels: Uint8ClampedArray): Uint8Array {
  const bytes = new Uint8Array(referenceBytes);
  bytes.set([90, 82, 70, 49]); // ZRF1
  const header = new DataView(bytes.buffer);
  header.setUint32(4, referenceWidth, true);
  header.setUint32(8, referenceHeight, true);
  header.setUint32(12, stride, true);
  for (let row = 0; row < referenceHeight; row++) {
    const start = row * referenceWidth * 4;
    bytes.set(pixels.subarray(start, start + referenceWidth * 4), headerSize + row * stride * 4);
  }
  return bytes;
}
