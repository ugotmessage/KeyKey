import Foundation
@main struct Tests {
    @MainActor static func main() async throws {
        typealias R = LocalSemanticReranker
        let r = R(capacity:2)
        let p = R.Proposal(paths:[.init(text:"周k線"),.init(text:"周k現")],protected:false,ambiguous:true,mixed:true,margin:0.1)
        func waitReady() async throws {
            for _ in 0..<200 where !r.ready { try await Task.sleep(nanoseconds:1_000_000) }
            precondition(r.ready)
        }
        func query(_ key: String) async -> [Double]? {
            await withCheckedContinuation { c in r.request(p,readings:key){ c.resume(returning:$0) } }
        }
        r.warm { throw CocoaError(.fileNoSuchFile) }
        let missing = await query("missing")
        precondition(missing == nil)
        r.warm { { _ in Thread.sleep(forTimeInterval:0.09); return [-1,0] } }
        try await waitReady()
        let start = DispatchTime.now()
        let expired = await query("late")
        print("fallback ms",Double(DispatchTime.now().uptimeNanoseconds-start.uptimeNanoseconds)/1e6)
        precondition(expired == nil)
        try await Task.sleep(nanoseconds:100_000_000)
        precondition(r.count==0)
        r.warm { { words in precondition(words==["周k線","周k現"]); return [-5,-2] } }
        try await waitReady()
        for key in ["a","b","a","c"] { let result=await query(key); precondition(result==[-2,0]) }
        precondition(r.count==2)
        let t=DispatchTime.now()
        for _ in 0..<1000 { r.request(p,readings:"c"){ precondition($0==[-2,0]) } }
        print("mean cache ms",Double(DispatchTime.now().uptimeNanoseconds-t.uptimeNanoseconds)/1e9)
        r.disable()
        precondition(!r.ready && r.count==0)
    }
}
