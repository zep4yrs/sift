// Optional Sift deep reader. One RGB frame on stdin, short UTF-8 OCR on stdout.
// Uses the llama.cpp / mtmd C API at b13793. No server, no network, no temp images.
#include <cstdio>
#include <cstdint>
#include <cstring>
#include <vector>
#include <string>
#include <algorithm>
#include <memory>
#include <io.h>
#include <fcntl.h>
#include "llama.h"
#include "mtmd.h"
#include "mtmd-helper.h"
#include "ggml-backend.h"

template<class T,void (*F)(T*)> using Handle=std::unique_ptr<T,decltype(F)>;
static bool readBuffer(void* buffer, size_t bytes) {
    return fread(buffer,1,bytes,stdin)==bytes;
}

int main() {
    if (_setmode(_fileno(stdin),_O_BINARY)==-1||_setmode(_fileno(stdout),_O_BINARY)==-1) return 1;
    uint32_t wh[2];
    if (!readBuffer(wh,sizeof wh)||!wh[0]||!wh[1]||wh[0]>1400||wh[1]>1400) return 2;
    std::vector<unsigned char> rgb(size_t(wh[0])*wh[1]*3);
    if (!readBuffer(rgb.data(),rgb.size())) return 3;
    ggml_backend_load_all();
    llama_backend_init();
    auto mp=llama_model_default_params();
    mp.n_gpu_layers=0;
    Handle<llama_model,llama_model_free> model(llama_model_load_from_file("GLM-OCR-Q8_0.gguf",mp),llama_model_free);
    if (!model) return 4;
    auto cp=llama_context_default_params();
    cp.n_ctx=1536;
    cp.n_batch=384;
    cp.n_ubatch=384;
    cp.n_threads=cp.n_threads_batch=4;
    Handle<llama_context,llama_free> ctx(llama_init_from_model(model.get(),cp),llama_free);
    if (!ctx) return 5;
    auto params=mtmd_context_params_default();
    params.use_gpu=false;
    params.print_timings=false;
    params.n_threads=4;
    params.warmup=false;
    params.image_min_tokens=36;
    params.image_max_tokens=256;
    Handle<mtmd_context,mtmd_free> vision(mtmd_init_from_file("mmproj-GLM-OCR-Q8_0.gguf",model.get(),params),mtmd_free);
    if (!vision) return 6;
    Handle<mtmd_bitmap,mtmd_bitmap_free> bitmap(mtmd_bitmap_init(wh[0],wh[1],rgb.data()),mtmd_bitmap_free);
    if (!bitmap) return 7;
    const mtmd_bitmap* frames[]={bitmap.get()};
    const std::string prompt=std::string("[gMASK]<sop><|user|>\n")+mtmd_default_marker()+"Text Recognition:<|assistant|>\n";
    const mtmd_input_text input={prompt.c_str(),prompt.size(),false,true};
    Handle<mtmd_input_chunks,mtmd_input_chunks_free> chunks(mtmd_input_chunks_init(),mtmd_input_chunks_free);
    if (!chunks||mtmd_tokenize(vision.get(),chunks.get(),&input,frames,1)) return 8;
    llama_pos past=0;
    if (mtmd_helper_eval_chunks(vision.get(),ctx.get(),chunks.get(),0,0,384,true,&past)) return 9;
    auto vocab=llama_model_get_vocab(model.get());
    Handle<llama_sampler,llama_sampler_free> sampler(llama_sampler_init_greedy(),llama_sampler_free);
    std::string text;
    for(int i=0;i<80;i++){
        llama_token token=llama_sampler_sample(sampler.get(),ctx.get(),-1);
        if(llama_vocab_is_eog(vocab,token)) break;
        char piece[1024];
        auto n=llama_token_to_piece(vocab,token,piece,sizeof piece,0,false);
        if(n<0) return 10;
        text.append(piece,n);
        // We only need a short heading. The caller handles OCR uncertainty.
        if(text.size()>=12&&text.find('\n',text.find_first_not_of(" \n\r\t"))!=std::string::npos) break;
        if(text.size()>768)break;
        auto batch=llama_batch_get_one(&token,1);
        if(llama_decode(ctx.get(),batch))return 11;
    }
    if(text.empty()) return 12;
    if(fwrite(text.data(),1,text.size(),stdout)!=text.size())return 13;
    fflush(stdout);
    return 0;
}
