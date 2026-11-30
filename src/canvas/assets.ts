// Must be imported before Excalidraw: it tells the library where its fonts live. They are copied into `public/`, so
// they are served by the app itself and nothing is ever fetched from a CDN.
(window as unknown as { EXCALIDRAW_ASSET_PATH: string }).EXCALIDRAW_ASSET_PATH = '/excalidraw-assets/';
export {};
