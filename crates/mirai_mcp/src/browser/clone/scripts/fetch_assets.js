// browser_save_page, step 2: downloads each address with the page's own fetch (cookies included) and returns base64.
async (input) => {
  const MAX_BYTES = 6 * 1024 * 1024;
  const toBase64 = (blob) =>
    new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result).split(',')[1] || '');
      reader.onerror = () => reject(new Error('cannot read the file'));
      reader.readAsDataURL(blob);
    });
  const download = async (url) => {
    try {
      const response = await fetch(url, { credentials: 'include' });
      if (!response.ok) return { url, ok: false, status: response.status, error: 'status ' + response.status };
      const blob = await response.blob();
      if (blob.size > MAX_BYTES) return { url, ok: false, status: response.status, error: 'larger than 6 MB' };
      return { url, ok: true, status: response.status, contentType: response.headers.get('content-type') || blob.type || '', base64: await toBase64(blob) };
    } catch (error) {
      return { url, ok: false, status: 0, error: 'blocked or failed (often a cross-origin file without CORS)' };
    }
  };
  return Promise.all(input.urls.map(download));
}
