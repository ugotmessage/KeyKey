let sample = try JSONSerialization.jsonObject(with:Data(contentsOf:URL(fileURLWithPath:CommandLine.arguments[1]))) as! NSDictionary
let selection=(sample["candidates"] as! [String]).firstIndex(of:"線")!
let event:NSDictionary=["snapshot":sample,"index":selection]
let p = CorrectionReview.prefs
precondition(CorrectionReview.example(sample,index:selection,threshold:25)==nil)
precondition(CorrectionReview.example(sample,index:selection,threshold:30) != nil)
precondition(CorrectionReview.example(sample,index:0,threshold:100)==nil)
precondition(CorrectionReview.example(sample,index:999,threshold:100)==nil)
CorrectionReview.review(event)
precondition(!CorrectionReview.busy)
p.set(true,forKey:"enabled")
p.set(25,forKey:"threshold")
CorrectionReview.review(event)
precondition(!CorrectionReview.busy)
p.set(70,forKey:"threshold")
let start=Date()
CorrectionReview.review(event)
precondition(CorrectionReview.busy)
while CorrectionReview.busy && Date().timeIntervalSince(start)<30 {
    RunLoop.current.run(until:Date().addingTimeInterval(0.05))
}
precondition(!CorrectionReview.busy)
let labels=["preceding","following","both","boundary","uncertain","unavailable"]
let results=labels.filter { p.integer(forKey:$0)>0 }
print("category",results,"elapsed", Date().timeIntervalSince(start))
precondition(results.count==1 && results[0] != "unavailable")
p.removePersistentDomain(forName:testID)
precondition(results == ["boundary"])
