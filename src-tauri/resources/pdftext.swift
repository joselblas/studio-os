import Foundation
import PDFKit
// usage: pdftext file... ; prints JSON {path: {pages:n, text:"..."}}
var out: [String: [String: Any]] = [:]
for p in CommandLine.arguments.dropFirst() {
    guard let doc = PDFDocument(url: URL(fileURLWithPath: p)) else { out[p] = ["pages": 0, "text": "", "error": "cannot open"]; continue }
    if doc.isLocked { out[p] = ["pages": doc.pageCount, "text": "", "error": "locked"]; continue }
    var t = ""
    for i in 0..<doc.pageCount { if let pg = doc.page(at: i), let s = pg.string { t += "\n[page \(i+1)]\n" + s } }
    out[p] = ["pages": doc.pageCount, "text": t]
}
let data = try JSONSerialization.data(withJSONObject: out)
FileHandle.standardOutput.write(data)
