use crate::{App, domain::string, jobs, providers, uid};
use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};

pub const SERIES: &str = "image-studio";
const EPISODE: &str = "image-studio-library";
const IMAGE_LIMIT: usize = 24 * 1024 * 1024;

async fn library(a: &App) -> Result<()> {
    let mut tx = a.db.begin().await?;
    sqlx::query("INSERT INTO series(id,data) VALUES($1,$2) ON CONFLICT DO NOTHING")
        .bind(SERIES).bind(json!({"id":SERIES,"title":"生图工作台"})).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO episodes(id,series_id,data) VALUES($1,$2,$3) ON CONFLICT DO NOTHING")
        .bind(EPISODE).bind(SERIES).bind(json!({"id":EPISODE,"seriesId":SERIES})).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}

struct Raster { w: u32, h: u32, rgba: Vec<u8> }
fn decode(bytes: &[u8]) -> Result<Raster> {
    if bytes.len() > IMAGE_LIMIT { bail!("图片超过 24 MB"); }
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().context("图片不是受支持的 PNG；请检查模型输出格式")?;
    let (w, h) = reader.info().size();
    if w == 0 || h == 0 || w > 4096 || h > 4096 { bail!("图片宽高必须在 1 到 4096 像素内"); }
    let mut bytes = vec![0; reader.output_buffer_size().context("图片尺寸无效")?];
    let frame = reader.next_frame(&mut bytes)?;
    let mut rgba = Vec::with_capacity(w as usize * h as usize * 4);
    let channels = frame.color_type.samples();
    for pixel in bytes[..frame.buffer_size()].chunks_exact(channels) {
        match frame.color_type {
            png::ColorType::Rgba => rgba.extend(pixel),
            png::ColorType::Rgb => rgba.extend([pixel[0],pixel[1],pixel[2],255]),
            png::ColorType::Grayscale => rgba.extend([pixel[0],pixel[0],pixel[0],255]),
            png::ColorType::GrayscaleAlpha => rgba.extend([pixel[0],pixel[0],pixel[0],pixel[1]]),
            _ => bail!("PNG 颜色格式不支持"),
        }
    }
    Ok(Raster {w,h,rgba})
}
fn png_bytes(raster: &Raster) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes,raster.w,raster.h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&raster.rgba)?;
    }
    Ok(bytes)
}

async fn insert_asset(a: &App, bytes: &[u8], image: &Raster, kind: &str, details: Value) -> Result<Value> {
    let id = uid();
    let file = format!("{id}.png");
    let path = a.data.join("files").join(&file);
    let mut v = details;
    let record = v.as_object_mut().context("素材信息无效")?;
    record.extend(json!({"id":id,"file":file,"width":image.w,"height":image.h,"seriesId":SERIES,"kind":kind,"mime":"image/png","createdAt":crate::now(),"name":file}).as_object().unwrap().clone());
    tokio::fs::write(&path,bytes).await?;
    if let Err(e) = sqlx::query("INSERT INTO assets(id,series_id,episode_id,kind,data) VALUES($1,$2,$3,$4,$5)")
        .bind(&id).bind(SERIES).bind(EPISODE).bind(kind).bind(&v).execute(&a.db).await {
        let _ = tokio::fs::remove_file(path).await;
        return Err(e.into());
    }
    v.as_object_mut().unwrap().remove("file");
    Ok(v)
}

pub async fn upload(a: &App, role: &str, bytes: &[u8]) -> Result<Value> {
    let kind = match role {"source"=>"studio_source", "mask"=>"studio_mask", _=>bail!("素材类型无效")};
    let image = decode(bytes)?;
    if role == "mask" && !image.rgba.chunks_exact(4).any(|p|p[3]==0) { bail!("请先在图片上涂出要修正的区域"); }
    library(a).await?;
    insert_asset(a,bytes,&image,kind,json!({})).await
}

async fn studio_asset(a: &App, id: &str, mask: bool) -> Result<Value> {
    let v = a.get("assets",id).await?;
    if v["seriesId"] != SERIES || (v["kind"] == "studio_mask") != mask { bail!("请选择生图工作台里的有效素材"); }
    Ok(v)
}

pub async fn enqueue(a: &App, b: Value) -> Result<Value> {
    let mode=string(&b,"mode");
    let prompt=string(&b,"prompt");
    if prompt.trim().is_empty() || prompt.chars().count()>4000 { bail!("提示词须为 1 到 4000 字符"); }
    let size=string(&b,"size");
    if !matches!(size.as_str(),"auto"|"1024x1024"|"1536x1024"|"1024x1536") { bail!("图片尺寸选项无效"); }
    let quality=string(&b,"quality");
    if !matches!(quality.as_str(),"auto"|"low"|"medium"|"high") { bail!("画质选项无效"); }
    let refs=b["references"].as_array().context("参考图无效")?;
    let mask=string(&b,"maskId");
    if !match mode.as_str(){"generate"=>refs.is_empty()&&mask.is_empty(),"edit"=> (1..=4).contains(&refs.len())&&mask.is_empty(),"inpaint"|"outpaint"=>refs.len()==1&&!mask.is_empty(),_=>false} {
        bail!("文生图无需参考图；图生图需 1–4 张图；局部重绘或扩图需一张底图和选区");
    }
    let settings=a.settings().await?;
    let provider=&settings["image"];
    providers::configured(provider,if mode=="generate"{"/images/generations"}else{"/images/edits"})?;
    if mode!="generate" && provider["mode"]!="edits" { bail!("请在连接与设置选择支持图像编辑的模型与协议"); }
    if !mask.is_empty() {
        let base=studio_asset(a, refs[0].as_str().unwrap_or(""),false).await?;
        let stencil=studio_asset(a,&mask,true).await?;
        if base["width"]!=stencil["width"] || base["height"]!=stencil["height"] { bail!("选区和底图尺寸不一致"); }
    } else {
        for item in refs { studio_asset(a,item.as_str().unwrap_or(""),false).await?; }
    }
    library(a).await?;
    let mut c=a.db.acquire().await?;
    jobs::insert(&mut c,EPISODE,"studio_image",json!({"shotId":uid(),"prompt":prompt,"mode":mode,"size":size,"quality":quality,"references":refs,"maskId":mask,"providers":{"image":provider}})).await
}

pub async fn star(a: &App,id: &str,favorite: bool)->Result<Value> {
    studio_asset(a,id,false).await?;
    sqlx::query("UPDATE assets SET data=jsonb_set(data,'{favorite}',to_jsonb($2::boolean)) WHERE series_id=$1 AND id=$3")
        .bind(SERIES).bind(favorite).bind(id).execute(&a.db).await?;
    Ok(json!({"favorite":favorite}))
}

pub async fn state(a: &App)->Result<Value> {
    let settings=a.settings().await?;
    let p=&settings["image"];
    let assets:Vec<Value>=sqlx::query_scalar("SELECT data-'file' FROM assets WHERE series_id=$1 AND kind IN ('studio_image','studio_source') ORDER BY created_at DESC LIMIT 250").bind(SERIES).fetch_all(&a.db).await?;
    let jobs:Vec<Value>=sqlx::query_scalar("SELECT jsonb_build_object('id',id,'state',state,'error',error,'result',result,'prompt',input->'prompt','mode',input->'mode','createdAt',created_at) FROM jobs WHERE episode_id=$1 ORDER BY created_at DESC LIMIT 100").bind(EPISODE).fetch_all(&a.db).await?;
    Ok(json!({"assets":assets,"jobs":jobs,"configured":!["baseUrl","model","apiKey"].iter().any(|key|string(p,key).is_empty()),"canEdit":p["mode"]=="edits"}))
}

fn composite(base:&Raster, mask:&Raster, generated:&Raster)->Result<Raster> {
    if base.w!=mask.w || base.h!=mask.h { bail!("选区与底图尺寸不一致"); }
    let mut rgba=base.rgba.clone();
    for y in 0..base.h as usize {
        for x in 0..base.w as usize {
            let offset=(y*base.w as usize+x)*4;
            let opacity=mask.rgba[offset+3] as u16;
            if opacity==255 { continue; }
            let g=(y*generated.h as usize/base.h as usize*generated.w as usize+x*generated.w as usize/base.w as usize)*4;
            for c in 0..4 { rgba[offset+c]=((base.rgba[offset+c] as u16*opacity+generated.rgba[g+c] as u16*(255-opacity)+127)/255) as u8; }
        }
    }
    Ok(Raster{w:base.w,h:base.h,rgba})
}

async fn asset_bytes(a:&App,id:&str,mask:bool)->Result<Vec<u8>> {
    Ok(tokio::fs::read(a.asset_path(&studio_asset(a,id,mask).await?)?).await?)
}

pub async fn run(a:&App,j:&Value)->Result<Value> {
    let input=&j["input"];
    let p=&input["providers"]["image"];
    let mode=string(input,"mode");
    let prompt=string(input,"prompt");
    let size=string(input,"size");
    let quality=string(input,"quality");
    let generating=mode=="generate";
    let (url,key,model)=providers::configured(p,if generating{"/images/generations"}else{"/images/edits"})?;
    let mut request=a.http.post(url).bearer_auth(key).timeout(std::time::Duration::from_secs(420));
    let ids=input["references"].as_array().context("参考图无效")?;
    let mut base=None;
    let mut stencil=None;
    if generating {
        let mut body=json!({"model":model,"prompt":prompt,"n":1,"size":size});
        if quality!="auto" {body["quality"]=json!(quality);}
        request=request.json(&body);
    } else {
        let mut form=reqwest::multipart::Form::new().text("model",model).text("prompt",prompt.clone()).text("size",size);
        if quality!="auto" {form=form.text("quality",quality);}
        for (i,id) in ids.iter().enumerate() {
            let bytes=asset_bytes(a,id.as_str().unwrap_or(""),false).await?;
            if i==0 && !string(input,"maskId").is_empty(){base=Some(decode(&bytes)?);}
            form=form.part(if ids.len()==1{"image"}else{"image[]"},reqwest::multipart::Part::bytes(bytes).file_name(format!("image-{i}.png")).mime_str("image/png")?);
        }
        if base.is_some() {
            let bytes=asset_bytes(a,&string(input,"maskId"),true).await?;
            stencil=Some(decode(&bytes)?);
            form=form.part("mask",reqwest::multipart::Part::bytes(bytes).file_name("mask.png").mime_str("image/png")?);
        }
        request=request.multipart(form);
    }
    let mut response=request.send().await.map_err(|_|anyhow!("SUBMISSION_UNKNOWN:图片请求中断，请先核对服务商用量"))?;
    if !response.status().is_success(){bail!("图片服务 HTTP {}。请检查模型、尺寸、质量及所用的文生图/编辑协议。",response.status());}
    let mut bytes=Vec::new();
    while let Some(chunk)=response.chunk().await?{if bytes.len()+chunk.len()>IMAGE_LIMIT*2{bail!("图片接口返回内容太大")};bytes.extend(chunk);}
    let raw:Value=serde_json::from_slice(&bytes)?;
    let buf=if let Some(b64)=raw["data"][0]["b64_json"].as_str(){
        use base64::Engine;
        base64::engine::general_purpose::STANDARD.decode(b64)?
    } else {
        let url=raw["data"][0]["url"].as_str().context("图片模型没有返回 data[0].b64_json 或 data[0].url")?;
        let parsed=reqwest::Url::parse(url)?;
        if !matches!(parsed.scheme(),"https"|"http"){bail!("图片下载地址无效");}
        let mut res=a.http.get(parsed).send().await?.error_for_status()?;
        let mut decoded=Vec::new();
        while let Some(chunk)=res.chunk().await? {if decoded.len()+chunk.len()>IMAGE_LIMIT { bail!("图片下载超过 24 MB"); } decoded.extend(chunk); }
        decoded
    };
    let mut result=decode(&buf)?;
    let encoded=if let (Some(base),Some(mask))=(base,stencil) {result=composite(&base,&mask,&result)?;png_bytes(&result)?} else {buf};
    let metadata=json!({"prompt":prompt,"mode":mode,"parentId":ids.first(),"jobId":j["id"]});
    let asset=insert_asset(a,&encoded,&result,"studio_image",metadata).await?;
    Ok(json!({"assetId":asset["id"]}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_edit_keeps_unmasked_pixels_exact() {
        let base=Raster{w:2,h:1,rgba:vec![10,20,30,255, 40,50,60,255]};
        let mask=Raster{w:2,h:1,rgba:vec![0,0,0,255, 0,0,0,0]};
        let new=Raster{w:1,h:1,rgba:vec![200,185,170,255]};
        let result=composite(&base,&mask,&new).unwrap();
        assert_eq!(&result.rgba,[10,20,30,255,200,185,170,255]);
        assert_eq!(decode(&png_bytes(&result).unwrap()).unwrap().rgba,result.rgba);
    }
}
