import * as pdf from 'pdfjs-dist/legacy/build/pdf.mjs'
// The viewer of the library takes its other half from here.
;(globalThis as { pdfjsLib?: typeof pdf }).pdfjsLib = pdf
export { pdf }
