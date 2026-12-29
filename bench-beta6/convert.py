import sys,os
os.chdir(sys.argv[1])
os.environ['HF_HUB_OFFLINE']='1'
import numpy as np
import torch
import coremltools as ct
from transformers import BertForMaskedLM
class Mask(torch.nn.Module):
    def __init__(self):
        super().__init__()
        self.model=BertForMaskedLM.from_pretrained('mac',local_files_only=True,attn_implementation='eager',weights_only=True)
    def forward(self,ids,mask):
        emb=self.model.bert.embeddings(input_ids=ids)
        bias=(1.0-mask[:,None,None,:].float())*(-10000.0)
        return self.model.cls(self.model.bert.encoder(emb,attention_mask=bias,return_dict=False)[0])
torch.set_num_threads(3)
with torch.no_grad():
    x=torch.ones((1,16),dtype=torch.int32)
    trace=torch.jit.trace(Mask().eval(),(x,x),check_trace=False)
    model=ct.convert(trace,inputs=[ct.TensorType(name=n,shape=(1,16),dtype=np.int32) for n in ['ids','mask']],minimum_deployment_target=ct.target.macOS15,convert_to='mlprogram',compute_precision=ct.precision.FLOAT16,skip_model_load=True)
    model.save('MacBertFixed.mlpackage')
