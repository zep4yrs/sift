//! Offline inference via the Windows ML CPU backend. No runtime or model downloads.
use anyhow::{ensure, Result};
use windows::Win32::System::WinRT::ML::{
    ILearningModelSessionOptionsNative, ILearningModelSessionOptionsNative1,
};
use windows::{
    core::{Interface, HSTRING},
    Storage::Streams::RandomAccessStreamReference,
    AI::MachineLearning::{
        LearningModel, LearningModelBinding, LearningModelDevice, LearningModelDeviceKind,
        LearningModelSession, LearningModelSessionOptions, TensorFloat,
    },
};

pub struct Cpu(LearningModelSession);
impl Cpu {
    pub fn load(bytes: &[u8]) -> Result<Self> {
        crate::reader::winrt();
        let buf = crate::reader::stream(bytes)?;
        let reference = RandomAccessStreamReference::CreateFromStream(&buf)?;
        let model = LearningModel::LoadFromStream(&reference)?;
        let cpu = LearningModelDevice::Create(LearningModelDeviceKind::Cpu)?;
        // On supported Windows builds keep the local models from spinning
        // a pool across every core. System OCR remains independently managed.
        if let Ok(options) = LearningModelSessionOptions::new() {
            if let Ok(native) = options.cast::<ILearningModelSessionOptionsNative>() {
                // SAFETY: the options object is alive and the argument is a fixed positive count.
                unsafe {
                    native.SetIntraOpNumThreadsOverride(2)?;
                }
            }
            if let Ok(native) = options.cast::<ILearningModelSessionOptionsNative1>() {
                // SAFETY: false is represented by the WinRT boolean value 0.
                unsafe {
                    native.SetIntraOpThreadSpinning(0)?;
                }
            }
            if let Ok(session) = LearningModelSession::CreateFromModelOnDeviceWithSessionOptions(
                &model, &cpu, &options,
            ) {
                return Ok(Self(session));
            }
        }
        Ok(Self(LearningModelSession::CreateFromModelOnDevice(
            &model, &cpu,
        )?))
    }
    pub fn binding(&self) -> Result<LearningModelBinding> {
        Ok(LearningModelBinding::CreateFromSession(&self.0)?)
    }
    pub fn run(&self, binding: &LearningModelBinding, output: &str) -> Result<TensorFloat> {
        let result = self.0.Evaluate(binding, &HSTRING::new())?;
        Ok(result.Outputs()?.Lookup(&HSTRING::from(output))?.cast()?)
    }
    #[cfg(feature = "paddle")]
    pub fn vision(&self, input: &[f32], width: usize, height: usize) -> Result<Vec<f32>> {
        let tensor = TensorFloat::CreateFromShapeArrayAndDataArray(
            &[1, 3, height as i64, width as i64],
            input,
        )?;
        let binding = self.binding()?;
        binding.Bind(&HSTRING::from("x"), &tensor)?;
        let out = self.run(&binding, "fetch_name_0")?;
        let v = out.GetAsVectorView()?;
        let n = v.Size()?;
        ensure!(n > 0 && n <= 4_000_000, "视觉模型输出超出限制");
        let mut data = vec![0.0; n as usize];
        ensure!(v.GetMany(0, &mut data)? == n, "未能读取完整的识别结果");
        Ok(data)
    }
}
impl Drop for Cpu {
    fn drop(&mut self) {
        let _ = self.0.Close();
    }
}
