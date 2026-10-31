"""持续双下载方法回执拒绝短暂重叠、间断、未完成与伪帧覆盖。"""
import copy
import unittest
from measure_competition_local import validate

def fixture(control=False):
    samples=[{'atMs':n*100,'active':0 if control or n>=260 else 2 if n<130 else 1,
              'reading':0 if control or n>=260 else 1,'completed':0 if control or n<130 else 1 if n<260 else 2,
              'receivedBytes':0 if control or n>=260 else (n if n<130 else n-130)*1000} for n in range(301)]
    return {'passed':True,'stage':'competition-complete','readyMs':0,'phases':[{'name':'local-competition','timestampsMs':list(range(0,30017,16))}],
            'localCompetition':{'control':control,'fixture':{'taskIds':[] if control else [1,2],'bytes':176809,'sha256':'a'*64},
            'samples':samples,'operations':[{'name':name,'elapsedMs':10,'active':0 if control else 2} for name in ('page','settings-open','settings-close','activity')],
            'server':{'failed':False,'requests':[] if control else [{'startedMs':1,'finishedMs':12601,'bytes':176809},{'startedMs':12602,'finishedMs':25202,'bytes':176809}]}}}

class CompetitionTests(unittest.TestCase):
    def test_control_and_sustained_fixture(self):
        self.assertTrue(validate(fixture(),False));self.assertTrue(validate(fixture(True),True))
    def test_short_or_interrupted_dual_activity_is_not_sustained(self):
        for indices in (range(1,120),[65]):
            data=fixture()
            for i in indices:data['localCompetition']['samples'][i]['active']=1
            self.assertFalse(validate(data,False))
        data=fixture()
        for row in data['localCompetition']['samples']:row['receivedBytes']=0
        self.assertFalse(validate(data,False))
    def test_missing_samples_terminal_or_wire_proof_rejected(self):
        for field,value in [('completed',1),('active',1),('atMs',10000)]:
            data=fixture();data['localCompetition']['samples'][-1][field]=value;self.assertFalse(validate(data,False))
        data=fixture();del data['localCompetition']['samples'][10:21];self.assertFalse(validate(data,False))
        data=fixture();data['localCompetition']['server']['requests'][0]['finishedMs']=10;self.assertFalse(validate(data,False))
        data=fixture();data['localCompetition']['operations'][0]['active']=0;self.assertFalse(validate(data,False))
    def test_wrong_scope_types_and_frames_rejected(self):
        data=fixture();self.assertFalse(validate(data,True))
        for field,value in [('atMs',float('nan')),('active',True),('receivedBytes',-1)]:
            data=fixture();data['localCompetition']['samples'][1][field]=value;self.assertFalse(validate(data,False))
        data=fixture();data['phases'][0]['timestampsMs']=[0,16,32];self.assertFalse(validate(data,False))
        data=fixture();data['localCompetition']['operations'][0]['name']='other';self.assertFalse(validate(data,False))
        data=fixture();data['phases'][0]['timestampsMs']=[n+10000 for n in data['phases'][0]['timestampsMs']];self.assertFalse(validate(data,False))

if __name__=='__main__':unittest.main()
